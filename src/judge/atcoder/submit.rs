//! Submitting while a contest runs. At other times, AtCoder asks for a CAPTCHA, which is for people.

use scraper::Html;
use url::form_urlencoded;

use super::{Error, Problem, contest_url, get_private, selector, text};
use crate::http::{self, Client, parse_url};

/// A language that a task accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub id: String,
    /// The name with the version, such as `C++23 (GCC 15.2.0)`.
    pub name: String,
}

/// The submission page of a task.
#[derive(Debug, PartialEq, Eq)]
pub enum Page {
    Form(Form),
    /// Only a person in a browser can submit.
    Captcha,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Form {
    token: String,
    pub languages: Vec<Language>,
}

impl Problem {
    /// Gets the submission page.
    ///
    /// # Errors
    ///
    /// Fails without a login, or if the page is not available or has an unknown form.
    pub fn submission_page(&self, client: &Client) -> Result<Page, Error> {
        let url = self.submit_url();
        let html = String::from_utf8(get_private(client, &url)?)
            .map_err(|source| http::Error::NotUtf8 { url, source })?;
        parse_page(&html, &self.task)
    }

    /// Submits a solution once. It is accepted for judging if this succeeds.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::Refused`] if AtCoder doesn't take the submission. After other errors, it is
    /// unknown whether it did.
    pub fn submit(
        &self,
        client: &Client,
        form: &Form,
        language: &Language,
        code: &str,
    ) -> Result<(), Error> {
        let url = parse_url(&format!("{}/submit", contest_url(&self.contest)))?;
        let body = self.body(form, language, code);
        let content_type = "application/x-www-form-urlencoded";
        let response = client.post(&url, content_type, body.as_bytes())?;
        match (response.status, response.location) {
            (300..=399, Some(location)) if location.ends_with("/submissions/me") => Ok(()),
            (200..=499, _) => Err(Error::Refused),
            (status, _) => Err(http::Error::Status { url, status }.into()),
        }
    }

    fn body(&self, form: &Form, language: &Language, code: &str) -> String {
        form_urlencoded::Serializer::new(String::new())
            .append_pair("data.TaskScreenName", &self.task)
            .append_pair("data.LanguageId", &language.id)
            .append_pair("sourceCode", code)
            .append_pair("csrf_token", &form.token)
            .finish()
    }
}

fn parse_page(html: &str, task: &str) -> Result<Page, Error> {
    if html.contains("cf-turnstile") || html.contains("challenges.cloudflare.com") {
        return Ok(Page::Captcha);
    }
    let html = Html::parse_document(html);
    let token = html
        .select(&selector("input[name='csrf_token']")?)
        .find_map(|input| input.attr("value"))
        .filter(|token| !token.is_empty())
        .ok_or(Error::MalformedForm("token"))?;
    // The page has a list for each task of the contest.
    let id = format!("select-lang-{task}");
    let list = html
        .select(&selector("#select-lang > div")?)
        .find(|list| list.attr("id") == Some(&id))
        .ok_or(Error::MalformedForm("list of languages for the task"))?;
    let options = selector("option")?;
    let languages: Vec<_> = list
        .select(&options)
        .filter_map(|option| {
            let id = option.attr("value").filter(|id| !id.is_empty())?;
            Some(Language {
                id: id.to_owned(),
                name: text(option).trim().to_owned(),
            })
        })
        .collect();
    if languages.is_empty() {
        return Err(Error::MalformedForm("languages"));
    }
    Ok(Page::Form(Form {
        token: token.to_owned(),
        languages,
    }))
}

#[cfg(test)]
mod tests;
