#!/bin/sh
# Stands in for `oj`: every problem asks for the input doubled.
set -eu
echo "$*" >>"$FAKE_OJ_LOG"
subcommand=$1
shift
command='' dir='' url=''
while [ $# -gt 0 ]; do
  case $1 in
  -c) command=$2 && shift ;;
  -d) dir=$2 && shift ;;
  https://*) url=$1 ;;
  esac
  shift
done
case $subcommand in
download)
  mkdir -p "$dir"
  echo 21 >"$dir/a.in"
  case $url in *broken*) exit 1 ;; esac
  echo 42 >"$dir/a.out"
  ;;
test)
  for input in "$dir"/*.in; do
    [ "$(eval "$command" <"$input")" = "$(cat "${input%.in}.out")" ]
  done
  ;;
esac
