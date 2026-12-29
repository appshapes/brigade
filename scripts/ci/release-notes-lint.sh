#!/bin/sh
# usage: scripts/ci/release-notes-lint.sh <notes-file> <tag>
#
# The deterministic half of the release-notes gate (release-notes.yml): the drafted notes may not name anything
# that does not exist. A model composed them, and the v0.5.0 notes named a `/brigade:sessions` skill that did not
# exist at the time — a grounding slip that more thinking makes rarer and that this script makes impossible. (That
# skill was written later and is real now; the slip was naming it before it was.) It exits 1 on the
# first class of failure, printing one `FAIL:` line per finding so the writer's fix cycle can read them back, and
# `ok:` lines for what it checked. It reads nothing but the notes, the plugin tree, the changelog and these
# environment variables:
#
#   BRIGADE_NOTES_COMMANDS   the CLI's top-level commands, space-separated (release-notes.yml derives them from
#                            `brigade --help` of a fresh build; the tests set them by hand)
#   BRIGADE_NOTES_ASSETS     the release's asset names, space-separated (from `gh release view --json assets`)
#   BRIGADE_NOTES_SKILLS     optional: the plugin's skills and commands, space-separated; when unset they are read
#                            from plugin/skills/*/ and plugin/commands/*.md of the checkout
#   BRIGADE_NOTES_KIND       optional: `email` when the file is the release-notes email of
#                            send-release-notes.yml (card 43) rather than one release's notes; <tag> is then the
#                            newest release the email covers
#   BRIGADE_EMAIL_RENDERER   the email kind only: the path of the email's renderer (`go build
#                            ./cmd/brigade-release-email`), which reads the draft in -check mode
#   BRIGADE_NOTES_CHANGELOG  optional: the changelog whose section for the version says who must act; when unset,
#                            CHANGELOG.md of the checkout (the tests set a file of their own)
#
# Checks, in order: the file is non-empty and carries no placeholder; it names the released version and never
# "Unreleased"; every `/brigade:<name>` is a skill or command that exists; every backticked `brigade <verb>` (and
# every fenced line that starts with one) names a command the CLI has; every asset-shaped token it names shipped,
# and every shipped asset is named at least once; nothing secret-shaped is in it; and it carries the changelog's
# "who must act" lines right after its first line.
#
# An older release's asset (work item 750). Who downloads a file by a script is told the address they have and the
# one to change it to, so the changelog's lines can name a file that this release did not ship. Such a name passes in
# one place only: in the download address of the release that did ship it (its tag and the file have one version),
# and only when the changelog has that very address, so that the writer cannot make one up.
#
# Who must act (work item 418). Since work item 396 a changelog section opens with `**Who must act**` and a line
# each for a Team Member, a Team Admin and a Project Owner, and a release page is where many read them. The
# writer's prompt asks for them and a prompt holds nothing: so where the version's section opens with those lines,
# the four lines of the notes after the first are those four, in the changelog's words, each bullet on one line
# (the changelog wraps them, and a release page shows a newline as a break). One difference is allowed: a line
# that points to an entry as `below` may say `$pointer` (the variable, further down) for that word, because the
# notes need not keep the entry under its title; release-notes.yml's NOTES_ORDER names the same words, and a test
# holds the two together. A section that does not open with the lines asks nothing here. A finding prints the
# lines it wants, so that the fix is a copy. The lines are held to every other check as the rest of the notes
# are: one that trips a check is wrong in the changelog, and is mended there and the workflow run again. A test puts
# the newest section's lines through this script, so such a line fails `make test` before the release is cut.
#
# An email differs in four ways. It is not held to those lines: its brief turns them into a section of its own, in
# the reader's words. It lists no assets, so the asset check is skipped and BRIGADE_NOTES_ASSETS is
# not read. It leaves the repository for readers who never saw its tracker or its plans, so it may carry no
# address of anyone and no card or plan-row reference -- the changelog it is composed from is full of both. And
# it is laid out as HTML by a renderer that knows the brief's shape and nothing else (card 73), so the draft must
# render: a table, a quote, raw HTML, a nested list, a relative link or an image the checkout does not have is
# a finding here, with its line, rather than a surprise in the inbox.
set -u

notes=${1:-}
tag=${2:-}
if [ -z "$notes" ] || [ -z "$tag" ]; then echo "usage: scripts/ci/release-notes-lint.sh <notes-file> <tag>" >&2; exit 2; fi
[ -f "$notes" ] || { echo "FAIL: $notes does not exist" >&2; exit 1; }

fails=0
fail() { echo "FAIL: $*"; fails=$((fails + 1)); }
ok() { echo "ok: $*"; }
has_word() { # has_word <word> <space-separated list>
  case " $2 " in *" $1 "*) return 0 ;; esac
  return 1
}

version=${tag#v}
changelog=${BRIGADE_NOTES_CHANGELOG:-CHANGELOG.md}
kind=${BRIGADE_NOTES_KIND:-notes}
case $kind in
  notes|email) ;;
  *) echo "FAIL: BRIGADE_NOTES_KIND is neither unset nor email: $kind" >&2; exit 1 ;;
esac

# 1. Not empty, no placeholder, no "Unreleased".
if ! grep -q '[^[:space:]]' "$notes"; then fail "the notes are empty"; else ok "the notes are not empty"; fi
if grep -n -E 'TODO|TBD|FIXME|XXX' "$notes"; then fail "the notes carry a placeholder (above)"; else ok "no placeholder"; fi
if grep -n -i 'unreleased' "$notes"; then fail "the notes say Unreleased (above)"; else ok "no Unreleased"; fi

# 2. The released version is named, as a version.
if grep -q -F "$version" "$notes"; then ok "the notes name $version"; else fail "the notes never name version $version"; fi

# 3. Skills and slash commands: every /brigade:<name> exists.
skills=${BRIGADE_NOTES_SKILLS:-}
if [ -z "$skills" ]; then
  for d in plugin/skills/*/; do [ -d "$d" ] && skills="$skills $(basename "$d")"; done
  for f in plugin/commands/*.md; do [ -f "$f" ] && skills="$skills $(basename "$f" .md)"; done
fi
names=$(grep -o -E '/brigade:[A-Za-z0-9_-]+' "$notes" | sed 's|^/brigade:||' | sort -u)
for name in $names; do
  if has_word "$name" "$skills"; then ok "/brigade:$name exists"; else fail "/brigade:$name is not a skill or command of the plugin (have:$skills)"; fi
done

# 4. CLI commands: every `brigade <verb>` names a command the binary has.
commands=${BRIGADE_NOTES_COMMANDS:-}
[ -n "$commands" ] || fail "BRIGADE_NOTES_COMMANDS is unset: the CLI command list is required"
verbs=$( { grep -o -E '`brigade [a-z][a-z-]*' "$notes" | sed 's/^`brigade //'; grep -E '^[[:space:]]*brigade [a-z][a-z-]*' "$notes" | sed -E 's/^[[:space:]]*brigade ([a-z][a-z-]*).*/\1/'; } | sort -u)
for verb in $verbs; do
  if has_word "$verb" "$commands"; then ok "brigade $verb is a command"; else fail "brigade $verb is not a command of the CLI (have: $commands)"; fi
done

# 5. Assets: everything named shipped, and everything that shipped is named. Not for an email.
if [ "$kind" = notes ]; then
  assets=${BRIGADE_NOTES_ASSETS:-}
  [ -n "$assets" ] || fail "BRIGADE_NOTES_ASSETS is unset: the release's asset list is required"
  # A Windows binary ships as `brigade_<version>_windows_<arch>.exe` (card 133), so the token keeps its `.exe`:
  # without it, every release since 0.41.0 failed this check on its two Windows assets (runs 40600290134 to
  # 40977763342), the stem being named while the suffixed name shipped, and no notes were published.
  # A name in a download address is read with the address, which says whose release it is.
  file='brigade(-server)?_[0-9][A-Za-z0-9.+-]*_[a-z0-9]+_[a-z0-9]+(\.exe)?|checksums\.txt'
  names=$(grep -o -E "(https://[A-Za-z0-9./_-]+/releases/download/[A-Za-z0-9.-]+/)?($file)" "$notes" | sort -u)
  for name in $names; do
    token=${name##*/}
    if [ "$name" != "$token" ]; then
      of=${name%/*} of=${of##*/}
      # The address as a whole word of the changelog, not the beginning of a longer one.
      if [ "$of" != "$tag" ] && [ -r "$changelog" ] && tr -c 'A-Za-z0-9./:_+-' '\n' < "$changelog" | grep -q -x -F -- "$name"; then
        case $token in
          brigade_"${of#v}"_*|brigade-server_"${of#server-v}"_*|brigade-server_"${of#v}"_*) ok "asset $token is the release $of's, at the address the changelog gives"; continue ;;
        esac
      fi
    fi
    if has_word "$token" "$assets"; then ok "asset $token shipped"; else fail "asset $token is named but did not ship (have: $assets)"; fi
  done
  for asset in $assets; do
    if grep -q -F "$asset" "$notes"; then :; else fail "shipped asset $asset is not named in the notes"; fi
  done
fi

# 6. Nothing secret-shaped.
if grep -n -E 'sbp_[A-Za-z0-9]{20,}|sb_secret_|eyJ[A-Za-z0-9_-]{20,}\.eyJ' "$notes"; then fail "the notes carry something secret-shaped (above)"; else ok "nothing secret-shaped"; fi

# 7. An email only: nobody's address, and nothing that points into the tracker or the plans.
if [ "$kind" = email ]; then
  if grep -n -E '[A-Za-z0-9._%+-]+@([A-Za-z0-9-]+\.)+[A-Za-z]{2,}' "$notes"; then fail "the email carries an address (above)"; else ok "no address"; fi
  if grep -n -i -E '(^|[^A-Za-z])(card|ticket)s? #?[0-9]+|\(work[ -]items? #?[0-9]+|(^|[^A-Za-z])work[ -]items? #[0-9]+|(^|[^A-Za-z0-9])P[0-9]+-[0-9]+' "$notes"; then fail "the email names a card, a work item or a plan row (above)"; else ok "no card, work item or plan row"; fi
fi

# 8. An email only: the draft renders. The renderer reads the draft from the checkout's root (an image's
#    file must exist there) and prints every finding on its own line.
if [ "$kind" = email ]; then
  renderer=${BRIGADE_EMAIL_RENDERER:-}
  if [ -z "$renderer" ]; then
    fail "BRIGADE_EMAIL_RENDERER is unset: the email's renderer is required"
  elif findings=$("$renderer" -check -in "$notes" -root . 2>&1); then
    ok "the draft renders as the email"
  else
    printf '%s\n' "$findings"
    fail "the draft does not render as the email (above)"
  fi
fi

# 9. One release's notes only: the changelog's "who must act" lines, right after the first line (the header).
pointer='in [the changelog](https://github.com/appshapes/brigade/blob/master/CHANGELOG.md)'
# The notes' second to fifth lines that are not blank. With `swap` 1, a line that points to the changelog is
# read as saying `below`. A line in brackets stands for a blank line that is missing: before the second line,
# without which a release page runs the heading into the first sentence, and after the fifth, without which it
# runs what follows into the last bullet. Neither is a line of the changelog, so either one is a difference.
notes_lines() {
  awk -v pointer="$pointer" -v swap="$1" '
    /^[[:space:]]*$/ { blank = 1; next }
    { seen++; spaced = blank; blank = 0 }
    seen < 2 { next }
    seen == 2 && !spaced { print "(no blank line before these lines)" }
    seen > 5 { if (!spaced) print "(no blank line after these lines)"; exit }
    {
      sub(/[[:space:]]+$/, "")
      out = ""
      while (swap && (at = index($0, pointer)) > 0) { out = out substr($0, 1, at - 1) "below"; $0 = substr($0, at + length(pointer)) }
      print out $0
    }
  ' "$notes"
}
if [ "$kind" = notes ]; then
  section=1
  if [ -r "$changelog" ]; then
    # The section's opening lines, each bullet joined to one line: nothing when the section does not open with
    # them, and status 3 when the changelog has no such section. A first line that says who must act in
    # another form is printed as it is, and is then not the heading the next check asks for.
    want=$(awk -v version="$version" '
      function flush() { if (line != "") { print line; line = "" } }
      { sub(/[[:space:]]+$/, "") }
      !found { if (index($0, "## [" version "]") == 1) found = 1; next }
      $0 == "" { next }
      !opened { if ($0 != "**Who must act**" && tolower($0) !~ /who must act/) exit; opened = 1; print; next }
      /^- / { flush(); line = $0; next }
      /^[[:space:]]/ && line != "" { sub(/^[[:space:]]+/, ""); line = line " " $0; next }
      { exit }
      END { flush(); if (!found) exit 3 }
    ' "$changelog")
    section=$?
  fi
  if [ ! -r "$changelog" ]; then
    fail "$changelog cannot be read: what the notes are held to is not there"
  elif [ "$section" -eq 3 ]; then
    fail "$changelog has no section for $version: what the notes are held to is not there"
  elif [ "$section" -ne 0 ]; then
    fail "awk ended with status $section on $changelog: whether the notes are held to who must act is not known"
  elif [ -z "$want" ]; then
    ok "the changelog's section for $version does not open with who must act: none asked of the notes"
  elif [ "$(printf '%s\n' "$want" | sed -e 's/^\(- \*\*[A-Za-z ]*:\*\*\) [^ ].*$/\1 said/' | tr '\n' '|')" != '**Who must act**|- **Team Member:** said|- **Team Admin:** said|- **Project Owner:** said|' ]; then
    printf '%s\n' "$want" | sed 's/^/changelog: /'
    fail "the section for $version in $changelog opens with who must act, and its opening (above) is not the line \`**Who must act**\` and then three lines, for a Team Member, a Team Admin and a Project Owner in that order: mend the changelog"
  elif [ "$(notes_lines 0)" = "$want" ] || [ "$(notes_lines 1)" = "$want" ]; then
    ok "the notes carry the changelog's who must act lines after their first line"
  else
    printf '%s\n' "$want" | sed 's/^/want: /'
    fail "the notes do not carry the changelog's who must act lines: the four lines above, without the \`want: \` that marks them here, go after the notes' first line, which is the whole first sentence on one line and the only thing before them, with a blank line before them and a blank line after them; word for word, each on one line, and only the word \`below\` in them may read \`$pointer\`"
  fi
fi

if [ "$fails" -gt 0 ]; then echo "release-notes-lint: $fails finding(s)"; exit 1; fi
echo "release-notes-lint: clean"
