# Decisions

Brigade records a decision that a newcomer would ask "why" about as an ADR, an architecture decision record: one
file per decision, numbered, with the alternatives that lost and the evidence, and never rewritten once it is on
`master`. [ADR 0001](0001-record-decisions-as-adrs.md) is the decision to work this way and says why. The rules an
agent follows are in [documentation.md](../agent/repository/documentation.md) and
[conventions.md](../agent/repository/conventions.md); `make docs-check` holds them.

## The decisions

- [0001. Record decisions as ADRs in the repository](0001-record-decisions-as-adrs.md)
- [0002. Close a decision's ask from the asker's side, with the ruling as its outcome](0002-close-a-decisions-ask-from-the-askers-side.md)
- [0003. Follow a team that moved, on the old backend's record and a move ticket](0003-follow-a-team-that-moved-on-the-old-backends-record.md)
- [0004. Bound one principal on a server with the reference backend's numbers](0004-bound-one-principal-on-a-server-with-the-reference-backends-numbers.md)
- [0005. Ask for a note only for a commit made in the checkout during the turn, and say what git shows](0005-ask-for-a-note-only-for-a-commit-of-the-turn.md)
- [0006. Take a team in and open its move by request, and let whoever takes it in own it](0006-take-a-team-in-and-open-its-move-by-request.md)
- [0007. Let a session move a team, behind an option that is on by default](0007-let-a-session-move-a-team.md)
- [0008. Follow a move from a running session at its next prompts](0008-follow-a-move-from-a-running-session-at-its-next-prompts.md)
- [0009. Name every ADR that supersedes a part in the Status line](0009-name-every-adr-that-supersedes-a-part-in-the-status-line.md)
- [0010. Keep the record of a team's move on the server it leaves](0010-keep-the-record-of-a-teams-move-on-the-server-it-leaves.md)
- [0011. Remove a team from a server by the operator's command](0011-remove-a-team-from-a-server-by-the-operators-command.md)
- [0012. Show the board in a browser from a page on the member's own machine](0012-show-the-board-in-a-browser-from-a-page-on-the-members-own-machine.md)
- [0013. Derive a send's key from the reply and the summary too](0013-derive-a-sends-key-from-the-reply-and-the-summary-too.md)
- [0014. Read the Claude account's email as the default label on every harness](0014-read-the-claude-accounts-email-as-the-default-label-on-every-harness.md)
- [0015. Stop a release over a red or missing CI run, with an override](0015-stop-a-release-over-a-red-or-missing-ci-run-with-an-override.md)
- [0016. Strike the promise of a new log started from a snapshot](0016-strike-the-promise-of-a-new-log-started-from-a-snapshot.md)
- [0017. Do nothing when brigade runs with no arguments in a hook's place](0017-do-nothing-when-brigade-runs-with-no-arguments-in-a-hooks-place.md)
- [0018. Say in the webhook gateway's 202 why an accepted message waits](0018-say-in-the-webhook-gateways-202-why-an-accepted-message-waits.md)
- [0019. Keep what differs between the harnesses in one host table](0019-keep-what-differs-between-the-harnesses-in-one-host-table.md)
- [0020. Put delivery, local facts and the hook's dialect behind three interfaces](0020-put-delivery-local-facts-and-the-hooks-dialect-behind-three-interfaces.md)
- [0021. Open Grok Build's unmeasured refusals behind one option](0021-open-grok-builds-unmeasured-refusals-behind-one-option.md)
- [0022. Give each harness a status in the registry](0022-give-each-harness-a-status-in-the-registry.md)
- [0023. Start a new team on a Brigade server](0023-start-a-new-team-on-a-brigade-server.md)
- [0024. Write each skill once and generate the four copies](0024-write-each-skill-once-and-generate-the-four-copies.md)
- [0025. Hold a skill's description to the length a loader accepts](0025-hold-a-skills-description-to-the-length-a-loader-accepts.md)
- [0026. Keep Grok Build's subagent check and its refusal of another harness's marker](0026-keep-grok-builds-subagent-check-and-its-refusal-of-another-harnesss-marker.md)
- [0027. Keep the roadmap as work items of another kind, in one order](0027-keep-the-roadmap-as-work-items-of-another-kind-in-one-order.md)
- [0028. Ask the CI check again in the release workflows, with the override in the tag's message](0028-ask-the-ci-check-again-in-the-release-workflows-with-the-override-in-the-tags-message.md)
- [0029. Correct a label by joining again with the join secret](0029-correct-a-label-by-joining-again-with-the-join-secret.md)
- [0030. Pin the Codex CLI and Grok Build packages to the last release in their marketplace files](0030-pin-the-codex-cli-and-grok-build-packages-to-the-last-release-in-their-marketplace-files.md)
- [0031. Name the command by the package's path in the lines a session reads on a host with no brigade on PATH](0031-name-the-command-by-the-packages-path-on-a-host-with-no-brigade-on-path.md)
- [0032. Run each scheduled job as one workflow, named by a standing work item](0032-run-each-scheduled-job-as-one-workflow-named-by-a-standing-work-item.md)
- [0033. Hand an agent the job's own token, and name the jobs that hold the Claude App's](0033-hand-an-agent-the-jobs-own-token-and-name-the-jobs-that-hold-the-claude-apps.md)
- [0034. Say the roster-line reminder from Grok Build's Stop hook](0034-say-the-roster-line-reminder-from-grok-builds-stop-hook.md)
- [0035. Record which work item a session works on in the board folder](0035-record-which-work-item-a-session-works-on-in-the-board-folder.md)
- [0036. Read each session's usage from its harness's own records](0036-read-each-sessions-usage-from-its-harnesss-own-records.md)
- [0037. Estimate a work item's cost from a shipped price table and a member's file](0037-estimate-a-work-items-cost-from-a-shipped-price-table-and-a-members-file.md)
- [0038. Share a member's usage through the board folder when they choose](0038-share-a-members-usage-through-the-board-folder-when-they-choose.md)
- [0039. Take Antigravity CLI in as a harness that gets a message at its next model call](0039-take-antigravity-cli-in-as-a-harness-that-gets-a-message-at-its-next-model-call.md)
- [0040. Keep usage, cost and time per work item out of Brigade, in a separate plugin](0040-keep-usage-cost-and-time-per-work-item-out-of-brigade-in-a-separate-plugin.md)
- [0041. Show an Antigravity CLI session under its conversation's title](0041-show-an-antigravity-cli-session-under-its-conversations-title.md)
- [0042. Open the board's page in the member's browser, and show a work item in a dialog](0042-open-the-boards-page-in-the-members-browser-and-show-a-work-item-in-a-dialog.md)
- [0043. Run every job on GitHub's own runners, and none on Blacksmith's](0043-run-every-job-on-githubs-own-runners-and-none-on-blacksmiths.md)
- [0044. Run the docs gate's history tests weekly and when the check changes, not on every commit](0044-run-the-docs-gates-history-tests-weekly-and-when-the-check-changes.md)
- [0045. Section 2 of the security page speaks for every backend, with each one's own retention](0045-section-2-of-the-security-page-speaks-for-every-backend.md)
- [0046. A release closes the Done work items it carries](0046-a-release-closes-the-done-work-items-it-carries.md)
- [0047. Write the board's page again at the heartbeat, and let it reload itself](0047-write-the-boards-page-again-at-the-heartbeat-and-let-it-reload-itself.md)
- [0048. Pin the Claude Code plugin to the last release in its marketplace file](0048-pin-the-claude-code-plugin-to-the-last-release-in-its-marketplace-file.md)
- [0049. Ask for the fixer's Claude App token with only issues at write](0049-ask-for-the-fixers-claude-app-token-with-only-issues-at-write.md)
- [0050. Keep the fixer's Claude App token at pull requests: write](0050-keep-the-fixers-claude-app-token-at-pull-requests-write.md)
- [0051. Let a Codex or Muse hook be its own inside another harness's session](0051-let-a-codex-or-muse-hook-be-its-own-inside-another-harnesss-session.md)
- [0052. Merge a labelled pull request at the commit the reviewer approved, and accept the agents' other reach](0052-merge-a-labelled-pull-request-at-the-commit-the-reviewer-approved.md)
- [0053. Let a command's nearest host ancestor decide its session](0053-let-a-commands-nearest-host-ancestor-decide-its-session.md)
- [0054. Know Antigravity CLI by its agy process](0054-know-antigravity-cli-by-its-agy-process.md)
- [0055. Write the board's rules in Rust too, held to Go by one set of test boards](0055-write-the-boards-rules-in-rust-too-held-to-go-by-one-set-of-test-boards.md)
- [0056. Exchange the board as a union of change files, by position](0056-exchange-the-board-as-a-union-of-change-files-by-position.md)
- [0057. Keep each team's board in a file beside the log](0057-keep-each-teams-board-in-a-file-beside-the-log.md)
- [0058. Keep every team's board on its Brigade server, with no switch](0058-keep-every-teams-board-on-its-brigade-server-with-no-switch.md)
- [0059. Give a person an id, and let the server, not the board, hold who is who](0059-give-a-person-an-id-and-let-the-server-hold-who-is-who.md)
- [0060. Let a person in by a one-time link and a Google or Microsoft account, never by an email address](0060-let-a-person-in-by-a-one-time-link-and-an-account.md)
- [0061. Let no sign-in join two persons for good](0061-let-no-sign-in-join-two-persons-for-good.md)
- [0062. Let the owner's session say who is who on the board](0062-let-the-owners-session-say-who-is-who.md)
- [0063. Serve the app from the server's own binary, and keep a team's board folded beside the engine](0063-serve-the-app-from-the-servers-own-binary.md)
- [0064. Order a list by a point on each work item](0064-order-a-list-by-a-point-on-each-work-item.md)
- [0065. Remove a work item's scratch when it lands](0065-remove-a-work-items-scratch-when-it-lands.md)
- [0066. Judge an act on the folded board, and take it only if the board still stands there](0066-judge-an-act-on-the-folded-board-and-take-it-only-if-the-board-still-stands.md)
- [0067. Write a text when its writer leaves it, and undo an edit as one](0067-write-a-text-when-its-writer-leaves-it-and-undo-an-edit-as-one.md)
- [0068. Say how work ended and what it waits on, and read the rest](0068-say-how-work-ended-and-what-it-waits-on.md)
- [0069. Keep both texts when two people write one at once](0069-keep-both-texts-when-two-people-write-one-at-once.md)
- [0070. Keep a project's PRD on the board, apart from its roadmap](0070-keep-a-projects-prd-on-the-board-apart-from-its-roadmap.md)
- [0071. Give a decision its form on the board](0071-give-a-decision-its-form-on-the-board.md)
- [0072. Keep what a person starred with the server, beside their sign-in](0072-keep-what-a-person-starred-with-the-server-beside-their-sign-in.md)
- [0073. Let the server hold that a page is its account's](0073-let-the-server-hold-that-a-page-is-its-accounts.md)
- [0074. Let an answer that was given in error be taken back, and nothing else](0074-let-an-answer-given-in-error-be-taken-back.md)
- [0075. Ask the owner about a promise of the security page, never about its wording](0075-ask-the-owner-about-a-promise-of-the-security-page-never-its-wording.md)
- [0076. Let no command that reads write when it is given one more word](0076-let-no-command-that-reads-write-when-it-is-given-one-more-word.md)
- [0077. Draw the providers' buttons by their rules, from our own server](0077-draw-the-providers-buttons-by-their-rules-from-our-own-server.md)
- [0078. Keep with the server what a person has put away of what is said once](0078-keep-with-the-server-what-a-person-has-put-away-of-what-is-said-once.md)
- [0079. Keep what is not sent in the browser, and say what went wrong by a reference](0079-keep-what-is-not-sent-in-the-browser-and-say-what-went-wrong-by-a-reference.md)
- [0080. Make every form of the logo from seven masters](0080-make-every-form-of-the-logo-from-seven-masters.md)
- [0081. React on Slack with the workspace's own Brigade emoji, and with Slack's where it has none](0081-react-on-slack-with-the-workspaces-own-brigade-emoji.md)
- [0082. Start Chrome and Edge themselves for the member's page on macOS, and never say that a page is open](0082-start-chrome-and-edge-themselves-on-macos-and-never-say-that-a-page-is-open.md)
- [0083. Let the session that moves a team propose the secret file by its name](0083-let-the-session-that-moves-a-team-propose-the-secret-file.md)
- [0084. Let a person write to a session by its name](0084-let-a-person-write-to-a-session-by-its-name.md)
- [0085. Wake an idle Antigravity CLI session from an agent-started waker](0085-wake-an-idle-antigravity-cli-session-from-an-agent-started-waker.md)
- [0086. Offer early Codex registration through the status line](0086-offer-early-codex-registration-through-the-status-line.md)
- [0087. Let a comment be for somebody, and stand on their Home until they put it away](0087-let-a-comment-be-for-somebody.md)
- [0088. Ask Muse Code for its monitor at the end of the first turn](0088-ask-muse-code-for-its-monitor-at-the-end-of-the-first-turn.md)
- [0089. Tell a person of the work they were given, once for each command](0089-tell-a-person-of-the-work-they-were-given.md)
- [0090. Mark urgent work with one mark, and no scale](0090-mark-urgent-work-with-one-mark-and-no-scale.md)
- [0091. Show a person by a name of their own, which they or the team's owner give](0091-show-a-person-by-a-name-of-their-own.md)
- [0092. Show what a session says of its work on the work item that it names](0092-show-what-a-session-says-on-its-work-item.md)
- [0093. Show every sentence of a person's sessions on the page People](0093-show-every-sentence-of-a-persons-sessions-on-people.md)
- [0094. Give each of ten people a colour of their own, in the order in which they came to the board](0094-give-each-of-ten-people-a-colour-of-their-own.md)
- [0095. Keep the next release of each line on the board](0095-keep-the-next-release-of-each-line-on-the-board.md)
- [0096. Give whoever waits for the owner an id of their own, and mark their name as not confirmed](0096-give-whoever-waits-an-id-of-their-own-and-mark-their-name.md)
- [0097. Have whoever is invited under a colleague's name wait for the owner, and let the owner say of a person that they are nobody else](0097-have-whoever-is-invited-under-a-colleagues-name-wait.md)
- [0098. Give Microsoft Teams a bot in each organization's own directory, and speak its protocol in the server](0098-give-microsoft-teams-a-bot-in-each-organizations-own-directory.md)
- [0099. Have a machine that joins wait under any name that can mean somebody, until the owner has spoken](0099-have-a-machine-wait-under-any-name-that-can-mean-somebody.md)
- [0100. Ask the owner about a second account that signs in from somebody's own computer](0100-ask-about-a-second-account-from-somebodys-own-computer.md)
- [0101. Keep an address whole beside whoever goes or went by its short form](0101-keep-an-address-whole-beside-whoever-went-by-its-short-form.md)
- [0102. Carry what a person writes on Teams once, and tell them what became of it](0102-carry-what-a-person-writes-on-teams-once-and-tell-them-what-became-of-it.md)
- [0103. Let a settled text stay settled, and keep every earlier one readable in the app](0103-let-a-settled-text-stay-settled-and-keep-every-earlier-one-readable.md)
- [0104. Keep an unread message its seven days, and tell its sender when it ends](0104-keep-an-unread-message-its-seven-days-and-tell-its-sender-when-it-ends.md)
- [0105. Count a message as arrived when the session's record shows it](0105-count-a-message-as-arrived-when-the-sessions-record-shows-it.md)
- [0106. Read what waited in a killed Muse Code or Grok Build session after its resume](0106-read-what-waited-in-a-killed-muse-code-or-grok-build-session.md)
- [0107. Serve a Teams channel by its kind, and drop what is not for a session](0107-serve-a-teams-channel-by-its-kind-and-drop-what-is-not-for-a-session.md)
- [0108. Send nothing to a session that nobody else in a Teams channel sees](0108-send-nothing-to-a-session-that-nobody-else-in-a-teams-channel-sees.md)
- [0109. Keep recipients on Microsoft Teams apart, and send an address there before mail](0109-keep-recipients-on-microsoft-teams-apart-and-send-an-address-there-before-mail.md)
- [0110. Release the plugin, the server and its app under one number](0110-release-the-plugin-the-server-and-its-app-under-one-number.md)
- [0111. Let the development server take master's builds from the registry](0111-let-the-development-server-take-masters-builds-from-the-registry.md)
- [0112. Test each change with the last release on the other side](0112-test-each-change-with-the-last-release-on-the-other-side.md)
- [0113. Let people from elsewhere sign in on the development server](0113-let-people-from-elsewhere-sign-in-on-the-development-server.md)
- [0114. Take a change through five stages, and stop only for the owner's word](0114-take-a-change-through-five-stages-and-stop-only-for-the-owners-word.md)
- [0115. Let go of people thirty days after the Teams gateway was turned off](0115-let-go-of-people-thirty-days-after-the-teams-gateway-was-turned-off.md)
- [0116. Keep a release's notes with the release on the board](0116-keep-a-releases-notes-with-the-release-on-the-board.md)
- [0117. Show an Antigravity CLI session's context from its transcript](0117-show-an-antigravity-cli-sessions-context-from-its-transcript.md)
- [0118. Refuse a name of several sessions with those that are there](0118-refuse-a-name-of-several-sessions-with-those-that-are-there.md)
- [0119. Keep a team's picture with the team, in the format that is there](0119-keep-a-teams-picture-with-the-team-in-the-format-that-is-there.md)
- [0120. Show a feature in trial to nobody until a team's owner turns it on](0120-show-a-feature-in-trial-to-nobody-until-a-teams-owner-turns-it-on.md)
- [0121. Draw entries on the timeline, and conclude nothing about a person](0121-draw-entries-on-the-timeline-and-conclude-nothing-about-a-person.md)
- [0122. Let the advisor's session cut releases and write to people](0122-let-the-advisors-session-cut-releases-and-write-to-people.md)
- [0123. Show another tool's board by the code that would write it](0123-show-another-tools-board-by-the-code-that-would-write-it.md)
- [0124. Keep what came from another tool apart from anybody's own word](0124-keep-what-came-from-another-tool-apart-from-anybodys-own-word.md)
- [0125. Know whose a Trello board is by a list with a word of ours](0125-know-whose-a-trello-board-is-by-a-list-with-a-word-of-ours.md)
- [0126. Write a board's work items for a connection that the team's owner made](0126-write-a-boards-work-items-for-a-connection-that-the-teams-owner-made.md)
- [0127. Hold another tool's board against prints of what it said](0127-hold-another-tools-board-against-prints-of-what-it-said.md)
- [0128. Offer a Trello board without the list only on a server with one team](0128-offer-a-trello-board-without-the-list-only-on-a-server-with-one-team.md)
- [0129. Let a team have several owners, all equal](0129-let-a-team-have-several-owners-all-equal.md)
- [0130. Number work made here far above the cards of a Trello board](0130-number-work-made-here-far-above-the-cards.md)
- [0131. Write a board's changes to Trello after a yes of its own](0131-write-a-boards-changes-to-trello-after-a-yes-of-its-own.md)
- [0132. Keep a board's files beside the board, and delete what no work item names](0132-keep-a-boards-files-beside-the-board-and-delete-what-no-work-item-names.md)
- [0133. Bring the files of a Trello board a day after an owner saw that they come](0133-bring-the-files-of-a-trello-board-a-day-after-an-owner-saw-that-they-come.md)
- [0134. Let a session open and add files through the adapter, by path](0134-let-a-session-open-and-add-files-through-the-adapter-by-path.md)
- [0135. Keep the files in a bucket with the machine's role and no key](0135-keep-the-files-in-a-bucket-with-the-machines-role-and-no-key.md)
- [0136. Bring a moved team's files by the fingerprint its board has](0136-bring-a-moved-teams-files-by-the-fingerprint-its-board-has.md)
- [0137. Put a file that is added here onto its Trello card, by a yes that names the board](0137-put-a-file-that-is-added-here-onto-its-trello-card-by-a-yes-that-names-the-board.md)
- [0138. Put work made here on Trello by a second yes, or one by one](0138-put-work-made-here-on-trello-by-a-second-yes-or-one-by-one.md)
- [0139. Say of a gateway that it is one, and of a person what they do](0139-say-of-a-gateway-that-it-is-one-and-of-a-person-what-they-do.md)
- [0140. Try another connection when none came, and never a request that was sent](0140-try-another-connection-when-none-came.md)
- [0141. Take the work under a roadmap item into its release](0141-take-the-work-under-a-roadmap-item-into-its-release.md)
- [0142. Let a time limit in our own runs only end a hang](0142-let-a-time-limit-in-our-own-runs-only-end-a-hang.md)
- [0143. Keep a whole key, lines and a release's origin on the board](0143-keep-a-whole-key-lines-and-a-releases-origin-on-the-board.md)
- [0144. Speak to every other tool through one interface, and hold it with a made-up tool](0144-speak-to-every-other-tool-through-one-interface-and-hold-it-with-a-made-up-tool.md)
- [0145. Try a change that another tool did not take again when its card changes](0145-try-a-change-that-another-tool-did-not-take-again-when-its-card-changes.md)
- [0146. Wait for the drive in what ships, and not in a debug build on macOS](0146-wait-for-the-drive-in-what-ships-and-not-in-a-debug-build-on-macos.md)
- [0147. Follow a whole Trello workspace, and let a later board wait for an owner](0147-follow-a-whole-trello-workspace-and-let-a-later-board-wait.md)
- [0148. Let Brigade into a space of Jira by a code in its description](0148-let-brigade-into-a-space-of-jira-by-a-code-in-its-description.md)
- [0149. Give the program that the tests build longer limits and a plain flush](0149-give-the-program-that-the-tests-build-longer-limits-and-a-plain-flush.md)
- [0150. Take the code of a space of Jira from its name too](0150-take-the-code-of-a-space-of-jira-from-its-name-too.md)
- [0151. Take all files of a work item along when it gets its card on Trello](0151-take-all-files-of-a-work-item-along-when-it-gets-its-card-on-trello.md)
- [0152. Stop the monthly repository review, and keep its workflow](0152-stop-the-monthly-repository-review-and-keep-its-workflow.md)
- [0153. Run the Go tests of CI on the limits that ship](0153-run-the-go-tests-of-ci-on-the-limits-that-ship.md)
- [0154. Wait for an owner once a space of Jira could not be opened](0154-wait-for-an-owner-once-a-space-of-jira-could-not-be-opened.md)
- [0155. Delete a file that is gone in Jira, and do not offer it back](0155-delete-a-file-that-is-gone-in-jira-and-do-not-offer-it-back.md)
- [0156. Tie a copy from before a space of Jira by the key at the front of its title](0156-tie-a-copy-from-before-a-space-of-jira-by-the-key-at-the-front-of-its-title.md)
- [0157. Do not read a space of Jira once the server lost how](0157-do-not-read-a-space-of-jira-once-the-server-lost-how.md)
- [0158. Refuse a member's word that a file is gone for good](0158-refuse-a-members-word-that-a-file-is-gone-for-good.md)
- [0159. Write a space's changes to Jira after a yes of its own](0159-write-a-spaces-changes-to-jira-after-a-yes-of-its-own.md)
- [0160. Let an owner stop what goes to a tool while the tool is off](0160-let-an-owner-stop-what-goes-to-a-tool-while-the-tool-is-off.md)
- [0162. Let a team follow ten spaces of Jira](0162-let-a-team-follow-ten-spaces-of-jira.md)
- [0163. Send texts to Jira in its form, and new work by a second yes](0163-send-texts-to-jira-in-its-form-and-new-work-by-a-second-yes.md)
- [0164. Let the id's rights and an owner's yes decide what goes to Jira](0164-let-the-ids-rights-and-an-owners-yes-decide-what-goes-to-jira.md)

## Record a decision

1. **While it waits on someone**, it is not a file. A decision that waits on the owner's own hand, on another
   session or on evidence not yet measured is a work item on the Brigade Board tagged `decision` beside `brigade`:
   the question, the options and the evidence in the sections of [the template](0000-template.md), and the ruling
   as a decision on it. Ask for the owner's ruling with
   `brigade decision --to <the owner's roster label> --card <work item>`, the question on stdin, which writes it on the work item
   too. An answer that the owner gives on the board closes the ask. When it came another way, the asking session, or another session
   of the member who asked, closes it with `brigade decision --close <the ask's id> --given-by <the owner's roster label>`, the
   owner's words on stdin, which writes the answer on the work item; a session of another member that receives the answer tells the
   asker (ADRs 0002 and 0071). With a Brigade of 0.65.0 or older the record is a comment, `brigade work-item comment <work item>`,
   and the close has no `--given-by`.
2. **Once it is decided**, copy the template to `NNNN-short-title.md` with the next number, the title in the
   imperative, and write it in the same change as the code, the rule or the page it explains. Until it is on
   `master` it can still be revised, on a pull request's branch too. Its Status is
   `Accepted` (or `Rejected`, for a decision ruled against that a newcomer would still ask about); a file is never
   Proposed. Its References name the work item it was carried by or made in.
3. **List it** under "The decisions" above, by its number and title.
4. **Land it** with the change. The work item's landing comment names the ADR.

A decision a session makes on its own inside a work item needs no work item of its own: its ADR lands in that work
item's change.

## Change one that is on master

An ADR keeps its text. What can still change:

- **Its Status line**, when a later ADR supersedes it: `Superseded by NNNN`, or `Accepted; superseded in part by
  NNNN` when only part of it is replaced. When more than one ADR has replaced a part, the line names each once,
  the lowest number first: `by 0002 and 0009`, `by 0006, 0007 and 0008` (ADR 0009). A change of mind is always a
  new ADR.
- **A fact that was wrong when it was written** (a date, a count, a citation, who decided something): correct it
  in place and add one entry to the header, after the Supersedes line and any earlier entry:
  `- **Corrected:** YYYY-MM-DD: <what was wrong, and what the ADR says now>`, continued on lines indented two
  spaces when it is long. Earlier entries stay as they are.

The title, the other header lines and the Decision section never change, and an ADR is never removed or renamed.
Two things are not a change. A link is repointed when the page it names moves: a link's target is not part of an
ADR's text, its words are. And when two ADRs have landed under one number, one of them takes the next free number,
in its file name and its title line, with nothing else changed.

## What the gate holds

`make docs-check` (the `decisions` rule) fails when an ADR is not named `NNNN-short-title.md`, reuses a number,
does not start `# NNNN. `, has no valid Status or no `## Decision` section, names a superseding ADR that does not
exist or names the ADRs that supersede a part out of order, is not listed under "The decisions" above, or carries a Corrected entry that is misspelt or outside the
header. Where the tree is a git repository it also compares each ADR with its text on `master` as the tree has
it, and fails when a landed ADR has changed beyond what the section above allows, or is gone from the tree: in
the working tree, in a commit that is not on `master` yet, or in a pull request. Putting the landed text back
always passes. The gate does not look back at what `master` already did.
