import login from "../../demo/login.ansi" with { type: "text" };
import standings from "../../demo/standings.ansi" with { type: "text" };
import submit from "../../demo/submit.ansi" with { type: "text" };
import test from "../../demo/test.ansi" with { type: "text" };
import reactive from "../../demo/test-reactive.ansi" with { type: "text" };

/**
 * What the commands look like that need a real terminal, clipboard or browser, by the names of their
 * files. They are parts of the recordings of `tj demo`, which the tests of `tj` keep current.
 */
export const RECORDINGS: Record<string, string> = {
  "login.ansi": part(login, "tj login"),
  "standings.ansi": part(standings, "In a window with 120 columns"),
  "submit.ansi": `${part(submit, "tj submit")}\n${part(submit, "tj watch")}`,
  "test-interactive.ansi": part(test, "tj test -i"),
  "test-reactive.ansi": part(reactive, "tj test-reactive"),
};

/** Returns the command with the text, the comments on it and its output. */
function part(recording: string, text: string): string {
  const found = recording
    .split(/\n\n(?=\$ # )/)
    .find((command) =>
      command.split("\n").some((line) => line.startsWith("$ ") && line.includes(text)),
    );
  if (found === undefined) {
    throw new Error(`no recording has ${text}`);
  }
  return (
    found
      .trimEnd()
      .split("\n")
      // Lines that replace others start with escape sequences. Here they show each step instead.
      .map((line) => line.replace(/^.\[\d+A.\[J/, ""))
      .filter((line) => !line.startsWith("$ # In a window"))
      .map((line) => (/^\$ (# |tj )/.test(line) ? `\x1b[1;36m${line}\x1b[0m\n` : `${line}\n`))
      .join("")
  );
}
