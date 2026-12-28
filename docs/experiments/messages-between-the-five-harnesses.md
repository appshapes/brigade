# Does a session in any of the five harnesses write to a session in any other? (work item 720)

Date: 2026-12-28. The claim under test is requirement R40 of the project Brigade: Claude Code, Muse Code, Codex CLI, Grok Build and
Antigravity CLI on macOS and Linux, and Claude Code on Windows 11 too. The aim was to disprove it.

**Result: not disproved. All 70 messages arrived: 25 of 25 pairs on macOS, 25 of 25 on Linux, 10 of 10 between the two, and
10 of 10 between Claude Code on Windows 11 and the five harnesses on macOS.** Arrived does not always mean answered: Muse Code on macOS answered none of its seven,
and its session's record alone shows that they came (section 3).

## 1. The method

- **Real sessions on both sides.** Each harness ran in its own terminal window (tmux on macOS and Linux). An ordinary prompt asked the sending session
  to use Brigade, and its own model ran `brigade send`. A test script typed the prompts on macOS and Linux; a person typed them on Windows. No script ran a send.
- **One message for each ordered pair**, the five same-harness pairs included. Each receiver had finished its turn before the test began; some got a second
  message while they answered the first. Each body had two
  lines: a sum to say, and on the last line a code word of its own. An answer such as `HEARD-131-KITE` shows that the whole
  body arrived.
- **Arrival** was read from the receiver: its answer on the screen. For Muse Code, and for Claude Code on Windows, it was read from the session's own record.
- **Brigade:** the released 0.71.0 in every session, package and program. The team was a real one, on a Brigade server. All the sessions
  were one person's.

| Harness | Version | Mode on macOS (the member's settings) | Mode on Linux (the defaults) |
| --- | --- | --- | --- |
| Claude Code | 2.1.358 | auto | auto |
| Codex CLI | 0.180.0 | approval on request, with Codex's automatic reviewer | as installed; the approval setting was not recorded |
| Antigravity CLI | 1.6.4 | auto | auto |
| Grok Build, `--no-leader` | 1.0.116 | always-approve | auto-review |
| Muse Code | 1.5.5 | auto-review, `muse-spark-1.3` | auto-review, `muse-wonder-1.0` |

macOS was on arm64, Linux was Ubuntu 24.04.5 on x86_64, and Windows was Windows 11 Pro (build 26200) on ARM64.

**One system setting was changed on Linux before the first message**, for all five harnesses: `kernel.apparmor_restrict_unprivileged_userns`
was 0, where Ubuntu 24.04 has 1. Section 3 says why.

## 2. The pairs

| From \ to | Claude Code | Codex CLI | Antigravity CLI | Grok Build | Muse Code |
| --- | --- | --- | --- | --- | --- |
| Claude Code | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux |
| Codex CLI | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux |
| Antigravity CLI | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux |
| Grok Build | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux |
| Muse Code | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux | macOS, Linux |

- **Between machines:** Claude Code on macOS wrote to all five on Linux, and Claude Code on Linux to all five on macOS. The five on macOS had
  been idle for more than an hour, and each woke. For Grok Build it was 67 minutes.
- **Windows 11:** each of the five on macOS wrote to Claude Code on Windows, which answered about 1 second after each message came. Claude Code on
  Windows wrote to each of the five.
- **Install and join.** On Linux all five packages were installed by the commands of their pages, and the machine joined the team one time, with
  Claude Code's package. On Windows Claude Code's package was installed and joined.

## 3. What was seen beside that

- **Muse Code with `muse-spark-1.3` stayed silent at these messages.** Its record holds each of them whole, and shows that its model
  chose to do nothing. For two of them it gives the reason: the text looked like an injection. An ordinary question about the repository, sent through
  Brigade, was answered through Brigade with the right number after about a minute. Later that day a new session of the same model, with a `brigade` built from
  `master`, got three ordinary questions within two seconds. It answered all three through Brigade, 45 to 68 seconds after each was sent.
- **One `brigade send` failed, and its retry worked.** It was Muse Code's answer to that question: `unavailable`, "adapter did not finish within its
  deadline". Muse tried again, and 11 seconds after the failure the message was accepted. The cause is not known. It is not one of the 70 messages.
- **On this Ubuntu 24.04 machine Muse Code's shell did not work at first.** Its sandbox needs unprivileged user namespaces, which Ubuntu 24.04 restricts. Each
  command failed, a plain `echo` too, and so did Brigade's monitor: `bwrap: loopback: Failed RTM_NEWADDR: Operation not
  permitted`. After `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` a new session armed its monitor. The test of the day before, on
  the same system, did not meet this ([its report](idle-wake-on-the-latest-versions.md#4-linux)). The cause of the difference is not known. Assumption: that test started its
  sessions in another way, and the restriction did not apply to them.
- **Approvals on Linux.** Antigravity CLI asked once for its waker in one of two sessions. Grok Build's auto-review stopped Brigade's identity command
  and its monitor, and asked the person. No `brigade send` asked. In the Antigravity session that sent the messages, all
  `brigade` commands had been allowed at the waker's prompt.
- **The first download on Windows gave no result in its first run**, and that run was stopped by hand. The test script was then
  changed, so that it no longer caught the program's output, and the second run downloaded the program. The cause is not known: it can be the script. The launcher tries for up to about 3 minutes.

## 4. Not measured

The Linux pairs with Ubuntu's own value of the setting in section 1. Windows on x64, Linux on arm64, macOS on x86_64. Between macOS and Linux, a sender other than Claude Code. Stricter approval modes than those named. Messages between Linux and Windows. The Antigravity App and IDE.
