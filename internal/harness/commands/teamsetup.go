package commands

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"time"

	"golang.org/x/term"

	json "encoding/json/v2"

	"github.com/appshapes/brigade/internal/adapterkit"
	adapterlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/account"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/notice"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teammove"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/harness/teamstore/write"
	"github.com/appshapes/brigade/internal/protocol"
)

// This file is the repo-file team surface of P7-5 (the brief's §2 and
// §3): `team create` writes the committed `.brigade.json` and the local
// credential; `team join` is the member's one parameterless command; the
// per-checkout pin records the human's consent and the join secret gates
// every cross-team re-point. The frozen adapter protocol is driven as
// internal plumbing: the team key is the `--profile` value the child
// sees, and nothing on the wire changes.

// orphanMaxAge is how old a tmp-* credential directory must be before
// create and list prune it — long enough that a live create can never be
// swept, short enough that a crashed one does not linger for weeks.
const orphanMaxAge = time.Hour

// createOptions is `team create`'s parsed flag set, plus what --force
// carries from the file it replaces: the project's `sync` member (card
// 32), `gateway` member (card 48) and `polling` member (card 53), each
// nil when there is none; each *NotCarried is the fixed token saying why
// a member that was, or may have been, there did not come across (""
// when nothing was dropped).
type createOptions struct {
	url, key, name, label, adapter, secretFile string
	// certificate and createTokenFile are a Brigade server's (--adapter
	// rest): the pin of its own certificate in the stored spelling, and the
	// file that holds the operator's creation token.
	certificate, createTokenFile string
	force                        bool
	carriedSync                  *teamfile.SyncConfig
	syncNotCarried               string
	carriedGateway               *teamfile.GatewayConfig
	gatewayNotCarried            string
	carriedPolling               *teamfile.PollingConfig
	pollingNotCarried            string
}

// teamCreate implements the rebuilt `brigade team create` (brief §2):
// one command in the admin's terminal, cwd anywhere inside the checkout.
func (inv Invocation) teamCreate(raw rawArgs) error {
	opts, err := parseCreateFlags(raw.Rest, raw.Adapter, inv.Environ)
	if err != nil {
		return err
	}
	top, err := inv.requireToplevel("team create")
	if err != nil {
		return err
	}
	if err := checkSecretFileOutside(opts.secretFile, top); err != nil {
		return err
	}
	filePath := filepath.Join(top, teamfile.FileName)
	if _, statErr := inv.lstat(filePath); statErr == nil {
		if !opts.force {
			return &protocol.Error{
				Code:    protocol.CodeConflict,
				Message: "this project already has a " + teamfile.FileName + "; pass --force to replace it",
				Details: map[string]string{"reason": "team_file_exists"},
			}
		}
		// --force always replaces the file, as it did before card 32; it
		// carries the project's `sync` declaration across when the old file
		// parses and the member is usable (folder-sync plan §4.1), and
		// otherwise says so in one human line of finishCreate's report.
		opts.carriedSync, opts.syncNotCarried = teamfile.CarriedSync(filePath)
		opts.carriedGateway, opts.gatewayNotCarried = teamfile.CarriedGateway(filePath)
		opts.carriedPolling, opts.pollingNotCarried = teamfile.CarriedPolling(filePath)
	}
	req, choice, err := inv.createRequest(opts)
	if err != nil {
		return err
	}
	answer, tmpKey, t, err := inv.driveCreate(opts, req)
	if err != nil {
		return err
	}
	return inv.finishCreate(opts, top, filePath, req, choice, answer, tmpKey, t)
}

// parseCreateFlags parses `team create`'s flags; --secret-file is
// mandatory (owner ruling 1) and never absolutized (the archived
// DECISIVE finding: a relative path deposits a live secret inside the
// repository, the one place it must never exist). A leading `~/` is
// HOME's, not the cwd's (card 130).
//
// adapter is the --adapter the raw grammar took out of args, "" for the
// default. It decides what names the backend: a url and a publishable key
// for every adapter but `rest`, and for `rest`, a Brigade server (work
// item 89), a url alone, with the two flags only a server has.
func parseCreateFlags(args []string, adapter string, environ []string) (*createOptions, error) {
	var o createOptions
	fs := flag.NewFlagSet("team create", flag.ContinueOnError)
	fs.SetOutput(io.Discard)
	fs.StringVar(&o.url, "url", "", "")
	fs.StringVar(&o.key, "key", "", "")
	fs.StringVar(&o.name, "name", "", "")
	fs.StringVar(&o.label, "label", "", "")
	fs.StringVar(&o.adapter, "adapter", config.BundledAdapterName, "")
	fs.StringVar(&o.secretFile, "secret-file", "", "")
	fs.StringVar(&o.certificate, "certificate", "", "")
	fs.StringVar(&o.createTokenFile, "create-token-file", "", "")
	fs.BoolVar(&o.force, "force", false, "")
	if err := fs.Parse(args); err != nil || fs.NArg() > 0 {
		return nil, usage("team create takes --url, --key, --name, --label, --adapter, --secret-file and --force, and for --adapter rest --certificate and --create-token-file")
	}
	if adapter != "" {
		o.adapter = adapter
	}
	if err := checkCreateBackend(&o, environ); err != nil {
		return nil, err
	}
	if o.secretFile == "" {
		return nil, usage("team create needs --secret-file: the join secret goes to that file (0600), never to your terminal")
	}
	o.secretFile = expandHome(o.secretFile, environ)
	if !filepath.IsAbs(o.secretFile) {
		return nil, usage("--secret-file must be an absolute path outside this project (a relative path would land in the repository)")
	}
	return &o, nil
}

// checkCreateBackend holds what names the backend to the adapter that will
// be asked. A Brigade server has no key: its team file carries the url
// and, for a certificate no authority signed, that certificate's pin,
// which is read here as a person copies it (the server's start line, or
// openssl's colon form) and kept in the one stored spelling.
func checkCreateBackend(o *createOptions, environ []string) error {
	if o.adapter != config.BundledRestName {
		if o.url == "" || o.key == "" {
			return usage("team create needs --url and --key (the backend the team will live in)")
		}
		if o.certificate != "" || o.createTokenFile != "" {
			return usage("--certificate and --create-token-file are a Brigade server's: they go with --adapter rest")
		}
		return nil
	}
	if o.url == "" {
		return usage("team create --adapter rest needs --url (the server the team will live on)")
	}
	if o.key != "" {
		return usage("a Brigade server has no publishable key: leave --key out with --adapter rest")
	}
	if o.certificate != "" {
		pin, ok := adapterkit.NormalizeCertificatePin(o.certificate)
		if !ok {
			return usage("--certificate must be the SHA-256 fingerprint of the server's certificate: 64 hex digits, as the server's start line or openssl prints them")
		}
		if !strings.HasPrefix(strings.ToLower(o.url), "https://") {
			return usage("--certificate goes with an https --url: over http there is no certificate to pin")
		}
		o.certificate = pin
	}
	if o.createTokenFile != "" {
		o.createTokenFile = expandHome(o.createTokenFile, environ)
		if !filepath.IsAbs(o.createTokenFile) {
			return usage("--create-token-file must be an absolute path")
		}
	}
	return nil
}

// expandHome spells a leading `~/` of a --secret-file as the HOME it
// stands for (card 130). The join skill quotes the path it runs, so no
// shell expands it, and `~/brigade-<team>.secret` is the form the
// documentation gives. Only `~/` is expanded, never `~user/`, and only
// against an absolute HOME; anything else comes back as it was and meets
// the absolute-path refusal. The rest is appended, never Joined: Join
// would Clean a `..` away before checkSecretFileOutside could refuse it.
func expandHome(path string, environ []string) string {
	rest, ok := strings.CutPrefix(path, "~/")
	if !ok {
		return path
	}
	home := adapterkit.HomeDir(environ)
	if home == "" {
		return path
	}
	return strings.TrimRight(home, string(filepath.Separator)) + string(filepath.Separator) + rest
}

// checkSecretFileOutside refuses an absolute --secret-file that resolves
// inside the discovered repository toplevel: the secret must never live
// under the project directory, however it is spelled.
func checkSecretFileOutside(secretFile, top string) error {
	switch fileOutside(secretFile, top) {
	case outsideDotDot:
		return usage("--secret-file must not contain a `..` component; spell the path plainly")
	case outsideInside:
		return usage("--secret-file must not be inside this project: the join secret must never live under the repository")
	}
	return nil
}

// The two ways fileOutside finds a path wanting.
const (
	outsideDotDot = "dotdot"
	outsideInside = "inside"
)

// fileOutside is the rule for where a file that holds a secret may be
// named, for the join secret's file and for a move's ticket file alike: it
// answers outsideDotDot for a path with a `..` component, outsideInside
// for one under the checkout in either spelling, and "" for one that is
// neither.
func fileOutside(path, top string) string {
	// A `..` component is refused outright (P7-11, verifier finding): Dir
	// and Clean collapse `lnk/..` lexically, while the kernel resolves the
	// symlink first — so `<outside>/lnk/../x.secret` with `lnk` pointing
	// into the checkout would pass both spellings below and land inside.
	if slices.Contains(strings.Split(path, string(filepath.Separator)), "..") {
		return outsideDotDot
	}
	dir := filepath.Clean(filepath.Dir(path))
	// Both the literal spelling and the symlink-resolved one are checked:
	// a path may be inside the checkout under either form and must not
	// slip through the other (canonicalization can fail on a not-yet-
	// existing directory — the literal check still holds then).
	canonTop, terr := teamfile.Canonicalize(top)
	canonDir, derr := teamfile.Canonicalize(dir)
	if isUnder(dir, filepath.Clean(top)) || (terr == nil && derr == nil && isUnder(canonDir, canonTop)) {
		return outsideInside
	}
	return ""
}

// isUnder reports whether dir equals top or sits beneath it.
func isUnder(dir, top string) bool {
	return dir == top || strings.HasPrefix(dir+string(filepath.Separator), top+string(filepath.Separator))
}

// createRequest builds the stdin document from flags or the terminal.
// An omitted --label falls back to defaultLabel (card 24, part B). The
// prompt's brackets offer that default — `your display label
// [alice@example.com]: ` — but ONLY on the one path that prompts: a
// terminal create that also omitted --name. The documented invocation
// passes --name, and an in-session one must, so most creates send the
// default without asking; finishCreate names the label it sent in the
// report, which is the disclosure on those paths. The labelChoice says
// where the label came from, for the record finishCreate writes (card
// 191).
func (inv Invocation) createRequest(opts *createOptions) (*protocol.TeamCreateRequest, labelChoice, error) {
	name := opts.name
	choice := labelChoice{text: opts.label, source: teamstore.LabelFromFlag}
	var byDefault labelChoice
	if choice.text == "" {
		byDefault = inv.defaultLabel()
	}
	if name == "" {
		if !inv.Deps.isTerminal(inv.In) {
			return nil, labelChoice{}, usage("team create needs --name when stdin is not a terminal")
		}
		var err error
		if name, err = inv.promptLine("team name: "); err != nil {
			return nil, labelChoice{}, err
		}
		if choice.text == "" {
			prompt := "your display label (optional): "
			if byDefault.text != "" {
				prompt = "your display label [" + byDefault.text + "]: "
			}
			if choice.text, err = inv.promptLine(prompt); err != nil {
				return nil, labelChoice{}, err
			}
			choice.source = teamstore.LabelFromPrompt
		}
	}
	if choice.text == "" {
		choice = byDefault
	}
	req := &protocol.TeamCreateRequest{TeamName: name, HumanLabel: choice.text}
	if err := req.Validate(); err != nil {
		return nil, labelChoice{}, err
	}
	return req, choice, nil
}

// driveCreate runs the adapter half of create under a temp key: the
// backend (the url and the key for supabase, the url and the certificate
// pin for a Brigade server; the fs adapter's `profile init` takes only
// --force), then `team create` with the secret going straight to
// --secret-file, captured stdio throughout. A server's creation token is
// read by the adapter from its file and never passes through here.
func (inv Invocation) driveCreate(opts *createOptions, req *protocol.TeamCreateRequest) (*teamCreateAnswer, string, *target, error) {
	tmpKey, err := write.TempKey()
	if err != nil {
		return nil, "", nil, err
	}
	t, err := inv.dialectTarget(opts.adapter, tmpKey)
	if err != nil {
		return nil, "", nil, err
	}
	if _, err := write.PruneOrphans(t.configDir, orphanMaxAge, inv.Deps.now()); err != nil {
		inv.logger().Debug("orphan prune failed", "err", err)
	}
	initFlags := []string{"--force"}
	createFlags := []string{"--secret-file", opts.secretFile}
	switch opts.adapter {
	case config.BundledAdapterName:
		initFlags = []string{"--url", opts.url, "--key", opts.key}
	case config.BundledRestName:
		initFlags = teammove.RestBackendFlags(opts.url, opts.certificate)
		if opts.createTokenFile != "" {
			createFlags = append(createFlags, "--create-token-file", opts.createTokenFile)
		}
	}
	if _, err := t.client.Call(context.Background(), "profile", "init", initFlags, nil); err != nil {
		return nil, "", nil, err
	}
	env, err := t.client.Call(context.Background(), "team", "create", createFlags, req)
	if err != nil {
		return nil, "", nil, err
	}
	var answer teamCreateAnswer
	if err := json.Unmarshal(env.Result, &answer); err != nil || answer.TeamRef == "" {
		return nil, "", nil, protocolMismatch("team create answered without a team_ref")
	}
	return &answer, tmpKey, t, nil
}

// labelSent renders create's disclosure line: what the command published
// about the person who ran it. It reuses the roster's own member column,
// so the line reads exactly as the teammates' `brigade team members` will
// — an empty label (the `none` option, or an account that could not be
// read) says so plainly rather than being silently absent.
func labelSent(label, principalRef string) string {
	member := memberLine(label, principalRef)
	if member == "" {
		return "sent no display label; teammates see your sessions by their principal reference alone"
	}
	return "sent your display label: " + member + " — every member of this team, and whoever runs its backend, can see it"
}

// teamCreateAnswer is the captured `team create --secret-file` result:
// the secret went to the file and is not here.
type teamCreateAnswer struct {
	TeamRef      string `json:"team_ref"`
	TeamName     string `json:"team_name"`
	PrincipalRef string `json:"principal_ref"`
}

// finishCreate promotes the temp key, patches the binding's backend
// members (the harness owns adapter/url/publishable_key — correction 6),
// pins this checkout, and writes the 0644 team file at the toplevel. Its
// report names the label the request carried (card 24, part B): the
// prompt fires on one create path only, so this line is where every
// other one — the documented `--name` invocation, and every in-session
// create — says what was published about the person who ran it.
func (inv Invocation) finishCreate(opts *createOptions, top, filePath string, req *protocol.TeamCreateRequest, choice labelChoice, answer *teamCreateAnswer, tmpKey string, t *target) error {
	key := teamstore.Key(opts.adapter, opts.url, answer.TeamRef)
	if err := write.EnsureBinding(t.configDir, tmpKey, opts.adapter, opts.url, opts.key, opts.certificate,
		answer.TeamRef, answer.TeamName, answer.PrincipalRef); err != nil {
		return err
	}
	if err := write.Promote(t.configDir, tmpKey, key); err != nil {
		return err
	}
	inv.recordLabelOrigin(t.configDir, key, choice)
	canon, err := teamfile.Canonicalize(top)
	if err != nil {
		return fmt.Errorf("commands: canonicalize checkout: %w", err)
	}
	if err := write.Pin(t.configDir, canon, teamstore.Pin{
		Adapter: opts.adapter, URL: opts.url, PublishableKey: opts.key, Certificate: opts.certificate,
		TeamRef: answer.TeamRef, ConsentedAt: inv.Deps.now().UTC(),
	}); err != nil {
		return err
	}
	members := map[string]any{
		"version": 1, "adapter": opts.adapter, "url": opts.url,
		"team_ref":  answer.TeamRef,
		"team_name": protocol.SanitizeName(answer.TeamName),
	}
	// A Brigade server's file has no key, and names its certificate only
	// when one was pinned.
	if opts.key != "" {
		members["publishable_key"] = opts.key
	}
	if opts.certificate != "" {
		members["certificate"] = opts.certificate
	}
	if opts.carriedSync != nil {
		members["sync"] = opts.carriedSync
	}
	if opts.carriedGateway != nil {
		members["gateway"] = opts.carriedGateway
	}
	if opts.carriedPolling != nil {
		members["polling"] = opts.carriedPolling
	}
	doc, err := json.Marshal(members)
	if err != nil {
		return fmt.Errorf("commands: marshal team file: %w", err)
	}
	if err := adapterkit.WriteAtomicMode(filePath, append(doc, '\n'), 0o644); err != nil {
		return err
	}
	lines := []string{
		"created team \"" + protocol.SanitizeName(answer.TeamName) + "\" (" + sanitizeID(answer.TeamRef) + ")",
		labelSent(req.HumanLabel, answer.PrincipalRef),
		"wrote " + teamfile.FileName + " at the repository toplevel",
	}
	if opts.syncNotCarried != "" {
		// A fixed sentence and a token from the closed lists, never file
		// content: the old member is gone from the new file, and the
		// person who ran --force is the one who can put it back.
		lines = append(lines, "the previous "+teamfile.FileName+"'s sync member was not carried into the new file ("+
			opts.syncNotCarried+"); add it again if this project syncs folders")
	}
	if opts.gatewayNotCarried != "" {
		lines = append(lines, "the previous "+teamfile.FileName+"'s gateway member was not carried into the new file ("+
			opts.gatewayNotCarried+"); run make gateway-install again if this team has a mail gateway")
	}
	if opts.pollingNotCarried != "" {
		lines = append(lines, "the previous "+teamfile.FileName+"'s polling member was not carried into the new file ("+
			opts.pollingNotCarried+"); add it again if this team tunes its intervals")
	}
	return writeLines(inv.Out, append(lines,
		"the join secret is in "+opts.secretFile+" (0600); share it over a password-grade channel only",
		"next: git add "+teamfile.FileName+" && git commit && git push — the file carries only public values",
	)...)
}

// teamJoin implements the rebuilt parameterless `brigade team join`
// (brief §3): TTY-only on the repo-file path; a non-TTY join reads the
// one stdin document exactly as before and never opens the repo file.
func (inv Invocation) teamJoin(args []string) error {
	label, secretFile, err := parseJoinFlags(args)
	if err != nil {
		return err
	}
	if !inv.Deps.isTerminal(inv.In) && !inv.inSession() {
		return usage("team join without a terminal reads the stdin document form: pipe a TeamJoinRequest and pass --team (the scripted path) — the repo file is read at a terminal or inside a Claude Code session")
	}
	top, err := inv.requireToplevel("team join")
	if err != nil {
		return err
	}
	if secretFile != "" {
		secretFile = expandHome(secretFile, inv.Environ)
		// Create's rules, unchanged: absolute, and never under the
		// checkout in either spelling (P7-11). A join's file exists, so its
		// real location is checked too: a symlink outside the checkout to
		// a file inside it is inside. Nothing else about the file is
		// checked — not its mode, not its owner (owner ruling 4).
		if !filepath.IsAbs(secretFile) {
			return usage("--secret-file must be an absolute path outside this project (a relative path would land in the repository)")
		}
		if err := checkSecretFileOutside(secretFile, top); err != nil {
			return err
		}
		if resolved, rerr := filepath.EvalSymlinks(secretFile); rerr == nil {
			if err := checkSecretFileOutside(resolved, top); err != nil {
				return err
			}
		}
	}
	path, ok := teamfile.Discover(inv.mustGetwd())
	if !ok {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "this project has no " + teamfile.FileName + "; ask the team's administrator for it, or create the team with `brigade team create`",
			Details: map[string]string{"reason": "team_file_missing"},
		}
	}
	f, err := teamfile.Parse(path)
	if err != nil {
		return err
	}
	choice := labelChoice{text: label, source: teamstore.LabelFromFlag}
	if label == "" {
		// The default is resolved here, on the one path that can actually
		// join, and never inside firstJoin: reconsent calls that with an
		// empty choice for a re-point, and a re-consent must keep sending
		// what it always sent.
		choice = inv.defaultLabel()
	}
	return inv.joinWithFile(path, f, choice, secretFile)
}

// labelChoice is the label a create or join sends and where it came from
// (card 191): text is what goes on the wire, source is one of teamstore's
// LabelFrom* words, and accountFile names the Claude Code config file the
// account email was read from when source is LabelFromAccount. An empty
// text sends no label and records nothing, and an empty source leaves the
// record as it is.
type labelChoice struct {
	text, source, accountFile string
}

// recordLabelOrigin writes the label.json record after a create or join
// that sent a label (card 191). Best effort: the membership already
// exists and carries the label, so a record that cannot be written is a
// debug line and the removal of any earlier one, never a failed join;
// whoami then says the origin was not recorded.
func (inv Invocation) recordLabelOrigin(configDir, key string, c labelChoice) {
	if c.text == "" || c.source == "" {
		return
	}
	o := teamstore.LabelOrigin{Source: c.source, SentAt: inv.Deps.now().UTC(), LabelSHA256: teamstore.LabelDigest(c.text)}
	if c.source == teamstore.LabelFromAccount {
		o.AccountFile = c.accountFile
	}
	if err := write.LabelOrigin(configDir, key, o); err != nil {
		// An earlier record no longer describes the label just sent; its
		// digest already says so, and removing it says so to an older
		// reader too.
		inv.logger().Debug("label record not written", adapterlog.Err(err))
		if path, perr := teamstore.LabelOriginPath(configDir, key); perr == nil {
			_ = os.Remove(path)
		}
	}
}

// defaultLabel is the label a create or join sends when --label named
// none (card 24, part B). The `label` option decides: `none` sends
// nothing, a literal is that text, and `account` — the default when the
// option is absent — is the member's Claude account email, read from
// Claude Code's own config, read-only and best effort. A failure to read
// it is a debug line and an empty label, never a refusal: a member whose
// account cannot be read joins unlabelled, exactly as every member did
// before this version.
//
// The rule is account.Label's, the same on every harness and at a
// terminal (ADR 0014, work item 379).
func (inv Invocation) defaultLabel() labelChoice {
	option := inv.labelOption()
	text, file, err := account.Label(option, inv.Environ)
	if err != nil {
		// Diagnostic only, and deliberately without the value: whether
		// an email was found is a fact about the configuration; the
		// email itself is the member's and belongs in no log line.
		inv.logger().Debug("claude account email unavailable", adapterlog.Err(err))
	}
	if option == config.LabelAccount {
		return labelChoice{text: text, source: teamstore.LabelFromAccount, accountFile: file}
	}
	return labelChoice{text: text, source: teamstore.LabelFromOption}
}

// labelOption resolves the `label` option exactly the way this file
// resolves the config_dir option: inside a session from the start facts
// SessionStart wrote — plugin options never reach the Bash tool, so the
// facts are the only place an in-session command can read one (P7-11) —
// and at a terminal from the environment, where BRIGADE_LABEL stands in
// for the option as BRIGADE_CONFIG_DIR stands in for config_dir. A
// session whose facts are missing or unreadable falls back to the
// option's own default; every command that joins refuses on those facts
// a moment later anyway (dialectTarget).
func (inv Invocation) labelOption() string {
	if !inv.inSession() {
		return config.LabelOption(inv.Environ)
	}
	stateDir, err := config.BrigadeStateDir(inv.Environ)
	if err != nil {
		return config.LabelAccount
	}
	return inv.sessionLabelOption(stateDir)
}

// sessionLabelOption is labelOption inside a session whose state directory
// the caller already resolved (whoami's target carries it, card 191).
func (inv Invocation) sessionLabelOption(stateDir string) string {
	facts, err := inv.startFacts(stateDir)
	if err != nil {
		return config.LabelAccount
	}
	// Re-normalised on the way out: the facts file is the hook's, but a
	// label reaches the wire from here and is sanitised on every path.
	return config.ParseLabelOption(facts.LabelOption)
}

// parseJoinFlags: the two optional flags are --label and, since P7-11,
// --secret-file (the join secret read from a 0600 file — the only secret
// source inside a session, where stdin is /dev/null; accepted at a
// terminal too). Everything else comes from the project's team file.
func parseJoinFlags(args []string) (label, secretFile string, err error) {
	fs := flag.NewFlagSet("team join", flag.ContinueOnError)
	fs.SetOutput(io.Discard)
	fs.StringVar(&label, "label", "", "")
	fs.StringVar(&secretFile, "secret-file", "", "")
	if err := fs.Parse(args); err != nil || fs.NArg() > 0 {
		return "", "", usage("team join takes only --label and --secret-file; everything else comes from the project's " + teamfile.FileName)
	}
	return label, secretFile, nil
}

// joinWithFile runs the consent gate and either the first join (secret)
// or the re-consent path (brief §5 with the review's high fix: the
// secret is required for any pin rewrite that changes adapter, url or
// team_ref; only a publishable-key-only drift re-consents without one).
func (inv Invocation) joinWithFile(path string, f *teamfile.File, label labelChoice, secretFile string) error {
	t, err := inv.dialectTarget(f.Adapter, teamstore.Key(f.Adapter, f.URL, f.TeamRef))
	if err != nil {
		return err
	}
	canon, err := teamfile.Canonicalize(filepath.Dir(path))
	if err != nil {
		return fmt.Errorf("commands: canonicalize checkout: %w", err)
	}
	binding, berr := teamstore.LoadBinding(t.configDir, t.profile)
	if berr == nil && binding.TeamRef == f.TeamRef {
		// Only a label the command itself named goes on: the default is for
		// the join that makes a member, and a re-consent sends none.
		named := labelChoice{}
		if label.source == teamstore.LabelFromFlag {
			named = label
		}
		return inv.reconsent(t, canon, f, binding, named, secretFile)
	}
	if berr != nil && !bindingMissing(berr) {
		return berr
	}
	return inv.firstJoin(t, canon, f, label, secretFile)
}

// bindingMissing reports "no credential for this team yet": the raw
// fs.ErrNotExist or the kit's profile_missing config refusal — both mean
// the first-join path, not a failure.
func bindingMissing(err error) bool {
	if errors.Is(err, fs.ErrNotExist) {
		return true
	}
	var pe *protocol.Error
	return errors.As(err, &pe) && pe.Details["reason"] == "profile_missing"
}

// confirmGate shows the human what the file says before any secret is
// typed — host, name and ref from the file, the adapter named whenever
// it is not the bundled one (review low fix 6).
func (inv Invocation) confirmGate(f *teamfile.File, action string) error {
	line := action + " team \"" + nameLine(f.TeamName) + "\" (" + sanitizeID(f.TeamRef) + ") at " + attrLine(hostOf(f.URL))
	if f.Adapter != config.BundledAdapterName {
		line += " via adapter \"" + attrLine(f.Adapter) + "\""
	}
	if f.Certificate != "" {
		// What the file asks this machine to trust in place of an authority,
		// in full: a pin cut short is not one a person can compare.
		line += ", trusting the server certificate " + pinLine(f.Certificate)
	}
	if inv.inSession() {
		// No terminal to ask on — stdin is /dev/null — so the invocation
		// is the consent: typed by the person with `!`, or run by the model
		// through the Bash tool (where default mode shows the argv in a
		// permission dialog). The line below is what the transcript
		// records (P7-11). Every membership-grade path still needs the
		// secret file.
		return writeLines(inv.Out, line+" — consented by this invocation")
	}
	ok, err := inv.confirm(line + "? [y/N] ")
	if err != nil {
		return err
	}
	if !ok {
		return &protocol.Error{
			Code:    protocol.CodeUsage,
			Message: "join declined; nothing was changed",
			Details: map[string]string{"reason": "declined"},
		}
	}
	return nil
}

// firstJoin is the member's first join in this checkout: confirm, read
// the secret (no echo), check its embedded team ref against the file
// BEFORE any network (review medium fix 4 — no existence oracle), then
// the frozen stdin document to the adapter, then binding + pin.
func (inv Invocation) firstJoin(t *target, canon string, f *teamfile.File, label labelChoice, secretFile string) error {
	return inv.joinAs(t, canon, f, label, secretFile, didJoin)
}

// What a join that went through is said to have done. didRejoin is for a
// member of this machine who was put out and is back, and didRejoinAnew for
// one the backend made a new member of, because this machine had lost what
// it knew the earlier one by (rejoin).
const (
	didJoin       = "joined"
	didReconsent  = "re-consented"
	didRejoin     = "rejoined"
	didRejoinAnew = "joined as a new member of"
)

// joinAs is that join, under the word for what it does.
func (inv Invocation) joinAs(t *target, canon string, f *teamfile.File, label labelChoice, secretFile, did string) error {
	verb := strings.TrimSuffix(did, "ed")
	var secret string
	var err error
	// Whether this machine held a membership of the file's team when the
	// join began: one that appears while the member is asked was made by a
	// follow of this machine (below).
	before, berr := teamstore.LoadBinding(t.configDir, t.profile)
	member := berr == nil && before.TeamRef == f.TeamRef
	if inv.inSession() {
		// Inside a session the secret file is read AND checked — shape and
		// team — before the consent line is printed, so a refusal leaves
		// no half-record on stdout; at a terminal the gate comes first,
		// then the no-echo read, then the same checks.
		if secret, err = inv.joinSecret(secretFile); err != nil {
			return err
		}
		if err := checkJoinSecret(secret, f); err != nil {
			return err
		}
		if err := inv.confirmGate(f, verb); err != nil {
			return err
		}
	} else {
		if err := inv.confirmGate(f, verb); err != nil {
			return err
		}
		if secret, err = inv.joinSecret(secretFile); err != nil {
			return err
		}
		if err := checkJoinSecret(secret, f); err != nil {
			return err
		}
	}
	// From here to the pin the join holds the lock a follow holds (work item
	// 327): a session's hook can be following this team's move at this very
	// moment, and a join sent beside the follow's, before either has a
	// credential, leaves the backend two memberships of this machine. The
	// person has answered everything by now, so nobody is waited for under
	// the lock; and nothing can wait in a circle: each holder waits only for
	// its own adapter and the store, the one other lock either takes is the
	// pin store's, inside this one, and a waiter gives up after ten seconds.
	//
	// Gives up waiting, not joining. The lock is one for the whole store, a
	// follow holds it while it asks an old backend that may be slow or gone,
	// and a new follow is started each minute for each checkout: a join that
	// failed when its wait ran out would be refused, for this team or for
	// any other, by a hook the member did not start. A join is the member's
	// own command. When the lock is not had in time, or cannot be had at
	// all, it goes on without it; the follow reads the membership again
	// before it joins (teammove.Follow) and finds the one made here.
	if lock, lerr := teammove.Lock(t.configDir, inv.Deps.FollowLockWait); lerr != nil {
		inv.logger().Warn("a follow of a team's move holds this machine's lock, or the lock cannot be had; the join goes on without it", adapterlog.Err(lerr))
	} else {
		defer func() { _ = lock.Unlock() }()
	}
	if !member {
		if now, nerr := teamstore.LoadBinding(t.configDir, t.profile); nerr == nil && now.TeamRef == f.TeamRef && teamstore.VerifyBinding(now, f) == nil {
			// A follow of this machine joined the team there while the member
			// was asked: the machine is a member the file describes, and the
			// secret is not presented for a second membership.
			return inv.writePinAndReport(t, canon, f, did)
		}
	}
	answer, err := inv.sendJoin(t, f, secret, label)
	if err != nil {
		return err
	}
	if did != didRejoin || answer.PrincipalRef == before.PrincipalRef {
		return inv.writePinAndReport(t, canon, f, did)
	}
	if err := inv.writePinAndReport(t, canon, f, didRejoinAnew); err != nil {
		return err
	}
	return writeLines(inv.Out, "the member this machine was before ["+sanitizeID(shortPrincipal(before.PrincipalRef))+"] could not be used again; where it is still on the roster, the team's administrator takes it off")
}

// sendJoin sends one join to the backend the file names, with the secret
// and the label given, and records what it made on this machine: the
// binding, and where the label came from. It is the wire half of a first
// join and of a join that corrects a label (relabel).
func (inv Invocation) sendJoin(t *target, f *teamfile.File, secret string, label labelChoice) (*protocol.TeamJoinResult, error) {
	if err := inv.alignRestBackend(t, f); err != nil {
		return nil, err
	}
	backend, err := json.Marshal(teammove.JoinBackend(f))
	if err != nil {
		return nil, fmt.Errorf("commands: marshal backend: %w", err)
	}
	req := &protocol.TeamJoinRequest{JoinSecret: secret, HumanLabel: label.text, Backend: backend}
	env, err := t.client.Call(context.Background(), "team", "join", nil, req)
	if err != nil {
		return nil, err
	}
	var answer protocol.TeamJoinResult
	if uerr := json.Unmarshal(env.Result, &answer); uerr != nil || answer.Validate() != nil {
		return nil, protocolMismatch("team join answered a shape this build does not read")
	}
	if err := write.EnsureBinding(t.configDir, t.profile, f.Adapter, f.URL, f.PublishableKey, f.Certificate,
		answer.TeamRef, answer.TeamName, answer.PrincipalRef); err != nil {
		return nil, err
	}
	inv.recordLabelOrigin(t.configDir, t.profile, label)
	// A join there succeeded: what a follow of this machine recorded of a
	// join the backend refused under the membership it held is over, and
	// the next follow presents the move's ticket again where it has to
	// (teammove.RejoinPause).
	if err := write.ClearRejoinRefusal(t.configDir, t.profile); err != nil {
		inv.logger().Debug("the record of a refused join was not removed", adapterlog.Err(err))
	}
	return &answer, nil
}

// relabel is `team join --label <label>` on a machine that is already a
// member of the file's team (work item 326): the one way a member
// corrects the label a team holds for them. A backend has no request
// that changes a label, and needs none: a join whose secret names the
// team the profile is bound to is a rejoin (4.4.10), made with this
// machine's own credential, and on a rejoin that carries a label the
// backend keeps the membership and its principal and takes the label.
// So it needs the join secret, as a first join does, and nobody can send
// it for another member. The pin is not touched: the checkout is joined.
//
// The backend reads a session's label from the membership, so the roster
// and a message's sender carry the new one at once. What this machine
// keeps under a label does not move: a session's entry in a state folder
// takes the new one at its next start, and until then its `report
// subscribe` knows the earlier label as its own and replaces a
// subscription under it (ownLabels, work item 414).
//
// A label equal to the one this machine joined with sends no join.
func (inv Invocation) relabel(t *target, f *teamfile.File, binding *adapterkit.Profile, label labelChoice, secret string) error {
	name := nameLine(f.TeamName)
	if label.text == binding.HumanLabel {
		// The member named it, so the record of where the label came from
		// says the flag from now on.
		inv.recordLabelOrigin(t.configDir, t.profile, label)
		return writeLines(inv.Out, "unchanged: this machine joined team \""+name+"\" with the label "+strconv.Quote(labelLine(label.text))+" already")
	}
	// The lock a first join holds, for its reason: a follow of this team's
	// move may be joining on this machine now.
	if lock, lerr := teammove.Lock(t.configDir, inv.Deps.FollowLockWait); lerr != nil {
		inv.logger().Warn("a follow of a team's move holds this machine's lock, or the lock cannot be had; the join goes on without it", adapterlog.Err(lerr))
	} else {
		defer func() { _ = lock.Unlock() }()
	}
	answer, err := inv.sendJoin(t, f, secret, label)
	if err != nil {
		return err
	}
	// The label as the adapter kept it for the membership after this join,
	// which is what it sent; the flag's own text where the adapter keeps
	// none or did not write one.
	sent := label.text
	if now, nerr := teamstore.LoadBinding(t.configDir, t.profile); nerr == nil && now.HumanLabel != "" && now.HumanLabel != binding.HumanLabel {
		sent = now.HumanLabel
	}
	if answer.PrincipalRef != binding.PrincipalRef {
		// The backend did not know this machine's membership and made one:
		// say so, never that a label was changed.
		return writeLines(inv.Out, "joined team \""+name+"\" as a new member ["+sanitizeID(shortPrincipal(answer.PrincipalRef))+"] with the label "+strconv.Quote(labelLine(sent))+
			": the backend did not hold the membership this machine had")
	}
	// What the team held is not read: the machine's own record is what it
	// joined with, and a label a session's start filled in is not in it.
	was := "this machine had joined with no label"
	if binding.HumanLabel != "" {
		was = "this machine had joined with " + strconv.Quote(labelLine(binding.HumanLabel))
	}
	return writeLines(inv.Out, "label: team \""+name+"\" holds "+strconv.Quote(labelLine(sent))+" for this machine's membership now; "+was,
		"the team's roster and this member's messages carry it from now on; a digest subscription stays under the earlier label until brigade report subscribe is run again in a session that was already running")
}

// relabelSecret reads the join secret a correction of the label needs and
// checks it against the file, before anything is recorded or sent: a
// command that cannot go through leaves the checkout as it found it. It
// answers "" where nothing will be sent: no label was named, or the one
// the machine joined with.
func (inv Invocation) relabelSecret(f *teamfile.File, binding *adapterkit.Profile, label labelChoice, secretFile string) (string, error) {
	if label.text == "" || label.text == binding.HumanLabel {
		return "", nil
	}
	secret, err := inv.joinSecret(secretFile)
	if err != nil {
		return "", err
	}
	if err := checkJoinSecret(secret, f); err != nil {
		return "", err
	}
	return secret, nil
}

// alignRestBackend moves an existing profile of a Brigade server to the
// certificate the team file names now, before a join is sent to it. The
// adapter takes a join's backend only on a profile that names none
// (4.4.10) and answers `conflict` to another certificate, rightly: a
// request must not re-point a profile. Here the human has just consented
// to the file, so the explicit path, `profile init --force`, is the one to
// take. A profile that is not there yet, or that already agrees, is left
// alone.
func (inv Invocation) alignRestBackend(t *target, f *teamfile.File) error {
	if f.Adapter != config.BundledRestName {
		return nil
	}
	binding, err := teamstore.LoadBinding(t.configDir, t.profile)
	if err != nil {
		if bindingMissing(err) {
			return nil
		}
		return err
	}
	if binding.URL == f.URL && binding.Certificate == f.Certificate {
		return nil
	}
	return inv.repointRest(t, f)
}

// repointRest rewrites a Brigade server's backend in the adapter's profile
// and in the binding together: the url and the certificate pin.
func (inv Invocation) repointRest(t *target, f *teamfile.File) error {
	flags := append([]string{"--force"}, teammove.RestBackendFlags(f.URL, f.Certificate)...)
	if _, err := t.client.Call(context.Background(), "profile", "init", flags, nil); err != nil {
		return err
	}
	return write.PatchBindingBackend(t.configDir, t.profile, f.Adapter, f.URL, f.PublishableKey, f.Certificate)
}

// checkJoinSecret is the local half of a join, before any network (review
// medium fix 4 — no existence oracle): the secret parses, and its
// embedded team ref is the file's.
func checkJoinSecret(secret string, f *teamfile.File) error {
	parsed, err := protocol.ParseJoinSecret(secret)
	if err != nil {
		return err
	}
	if parsed.TeamRef() != f.TeamRef {
		return &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: "this secret is for a different team than this project's " + teamfile.FileName + " names; nothing was sent",
			Details: map[string]string{"reason": "secret_team_mismatch"},
		}
	}
	return nil
}

// reconsent handles `team join` where a credential for the file's team
// already exists: live membership via the core `session list`
// (correction 4); where the pin is the file's, that is all there is to ask,
// and a membership that ended is joined again; else the per-field diff
// against the pin, then either the secret-free key-only path (which also
// rewrites the binding — correction 1) or a fresh secret join for a
// cross-team move.
func (inv Invocation) reconsent(t *target, canon string, f *teamfile.File, binding *adapterkit.Profile, named labelChoice, secretFile string) error {
	pin, pinned, err := teamstore.LookupPin(t.configDir, canon)
	if err != nil {
		return err
	}
	if pinned && pin.Matches(f) && binding.PublishableKey == f.PublishableKey && binding.Certificate == f.Certificate {
		// All of this machine's files say joined, and they say it as well
		// where the membership ended at the backend: the administrator put
		// out whoever joined with a leaked secret, and this is the join they
		// were sent the new one for (work item 721). So the backend is asked.
		_, lerr := t.client.ListSessions(context.Background(), false)
		var refused *protocol.Error
		switch {
		case membershipEnded(lerr):
			return inv.rejoin(t, canon, f, binding, named, secretFile, lerr)
		case errors.As(lerr, &refused) && (refused.Code == protocol.CodeUnavailable || refused.Code == protocol.CodeRateLimited) &&
			secretFile == "" && (named.text == "" || named.text == binding.HumanLabel):
			// A backend that does not answer says nothing of the membership,
			// and there is nothing this command was given to do there.
			return writeLines(inv.Out, "already joined: this checkout is pinned to team \""+f.TeamName+"\" ("+sanitizeID(f.TeamRef)+"); whether the backend still holds the membership is not known, because it did not answer")
		case lerr != nil:
			return lerr
		}
		if named.text != "" {
			secret, err := inv.relabelSecret(f, binding, named, secretFile)
			if err != nil {
				return err
			}
			return inv.relabel(t, f, binding, named, secret)
		}
		return writeLines(inv.Out, "already joined: this checkout is pinned to team \""+f.TeamName+"\" ("+sanitizeID(f.TeamRef)+")")
	}
	// A Brigade server whose certificate the file now names differently:
	// the profile still trusts the old one, so asking the server anything
	// through it would only say whether the old certificate is still
	// served. The credential is not in question; the change is reviewed
	// below and the profile is moved to the new pin.
	repinned := f.Adapter == config.BundledRestName && binding.Certificate != f.Certificate
	if !repinned {
		if _, err := t.client.ListSessions(context.Background(), false); membershipEnded(err) {
			return inv.rejoin(t, canon, f, binding, named, secretFile, err)
		} else if err != nil {
			// Not reached, or refused for another reason: a normal secret
			// join, which says what is in its way.
			return inv.firstJoin(t, canon, f, named, secretFile)
		}
	}
	if pinned {
		inv.printDiff(pin, f)
	}
	crossTeam := pinned && (pin.Adapter != f.Adapter || pin.URL != f.URL || pin.TeamRef != f.TeamRef)
	if crossTeam && inv.inSession() {
		// The membership-grade path prints its own consent line, after the
		// secret file has been checked: no half-record on a refusal.
		return inv.firstJoin(t, canon, f, named, secretFile)
	}
	// A label the command named is sent after the re-consent, and its secret
	// is read before anything is recorded: in a session before the consent
	// line, as a first join reads it, and at a terminal after the question.
	var secret string
	if inv.inSession() {
		if secret, err = inv.relabelSecret(f, binding, named, secretFile); err != nil {
			return err
		}
	}
	if err := inv.confirmGate(f, "re-consent to"); err != nil {
		return err
	}
	if crossTeam {
		// The high fix: a cross-team re-point is a membership-grade event.
		return inv.firstJoin(t, canon, f, named, secretFile)
	}
	if !inv.inSession() {
		if secret, err = inv.relabelSecret(f, binding, named, secretFile); err != nil {
			return err
		}
	}
	if binding.PublishableKey != f.PublishableKey {
		// Key-only drift: rewrite pin AND binding together, no secret.
		if f.Adapter == config.BundledAdapterName {
			if _, err := t.client.Call(context.Background(), "profile", "init",
				[]string{"--force", "--url", f.URL, "--key", f.PublishableKey}, nil); err != nil {
				return err
			}
		}
		if err := write.PatchBindingBackend(t.configDir, t.profile, f.Adapter, f.URL, f.PublishableKey, f.Certificate); err != nil {
			return err
		}
	}
	if repinned {
		// Certificate-only drift: the pin, the binding and the adapter's
		// profile move together, no secret.
		if err := inv.repointRest(t, f); err != nil {
			return err
		}
	}
	if err := inv.writePinAndReport(t, canon, f, didReconsent); err != nil {
		return err
	}
	if named.text != "" {
		return inv.relabel(t, f, binding, named, secret)
	}
	return nil
}

// membershipEnded reports whether a backend's refusal says that this
// machine is no member there any more: it does not know the credential, or
// the credential's principal is not in the team (4.5.7). Any other failure,
// a backend that cannot be reached first of all, says nothing of it.
func membershipEnded(err error) bool {
	var refused *protocol.Error
	return errors.As(err, &refused) && (refused.Code == protocol.CodeUnauthenticated || refused.Code == protocol.CodeUnauthorized)
}

// rejoin is the join of a member of this machine whose membership the
// backend no longer accepts, or who has no credential that it knows. It says
// which before it asks for the secret, which somebody who thought they were
// joined does not expect.
func (inv Invocation) rejoin(t *target, canon string, f *teamfile.File, binding *adapterkit.Profile, named labelChoice, secretFile string, why error) error {
	line := "the backend no longer accepts this machine's membership of team \"" + nameLine(f.TeamName) + "\""
	if refused := new(protocol.Error); errors.As(why, &refused) && refused.Code == protocol.CodeUnauthenticated {
		line = "this machine has no credential that the backend accepts for team \"" + nameLine(f.TeamName) + "\""
	}
	if err := writeLines(inv.Out, line+"; joining it again takes the team's current join secret"); err != nil {
		return err
	}
	return inv.joinAs(t, canon, f, labelAgain(t, binding, named), secretFile, didRejoin)
}

// labelAgain is the label a member who was put out joins again with: the
// one the command names, else the one this machine had joined with, and the
// record of where that came from stays what it was.
func labelAgain(t *target, binding *adapterkit.Profile, named labelChoice) labelChoice {
	if named.text != "" {
		return named
	}
	again := labelChoice{text: binding.HumanLabel}
	if o, err := teamstore.LoadLabelOrigin(t.configDir, t.profile); err == nil && o.Describes(again.text) {
		again.source, again.accountFile = o.Source, o.AccountFile
	}
	return again
}

// printDiff shows old → new for every drifted pin member.
func (inv Invocation) printDiff(pin *teamstore.Pin, f *teamfile.File) {
	pairs := []struct{ name, old, new string }{
		{"adapter", attrLine(pin.Adapter), attrLine(f.Adapter)},
		{"backend host", attrLine(hostOf(pin.URL)), attrLine(hostOf(f.URL))},
		{"publishable key", attrLine(pin.PublishableKey), attrLine(f.PublishableKey)},
		{"server certificate", pinLine(pin.Certificate), pinLine(f.Certificate)},
		{"team", sanitizeID(pin.TeamRef), sanitizeID(f.TeamRef)},
	}
	for _, p := range pairs {
		if p.old != p.new {
			_ = writeLines(inv.Out, "  "+p.name+": "+p.old+" → "+p.new)
		}
	}
}

// pinLine renders a certificate pin for a person: "none" for a file that
// trusts the usual authorities, and a pin in the stored spelling whole,
// since its characters are `sha256:` and hex and it is longer than the cap
// attrLine puts on a value. Anything else, which only a hand-edited store
// can hold, goes through attrLine.
func pinLine(pin string) string {
	switch {
	case pin == "":
		return "none"
	case adapterkit.ValidCertificatePin(pin):
		return pin
	default:
		return attrLine(pin)
	}
}

// writePinAndReport records consent and prints the one success line.
func (inv Invocation) writePinAndReport(t *target, canon string, f *teamfile.File, did string) error {
	if err := write.Pin(t.configDir, canon, teamstore.Pin{
		Adapter: f.Adapter, URL: f.URL, PublishableKey: f.PublishableKey, Certificate: f.Certificate,
		TeamRef: f.TeamRef, ConsentedAt: inv.Deps.now().UTC(),
	}); err != nil {
		return err
	}
	// What a follow of this checkout left for its sessions' prompts to say,
	// that the backend the file names did not answer, refused this machine's
	// membership, or names the backend the checkout joined as that one
	// names it, is over: the checkout is joined there now, on its member's
	// own word. It is one mark (config.MoveNotFollowedMark).
	_ = os.Remove(config.MoveNotFollowedMark(t.stateDir, t.configDir, canon))
	name := nameLine(f.TeamName)
	if inv.inSession() {
		head := did + " team \"" + name + "\" (" + sanitizeID(f.TeamRef) + ")"
		pid, perr := config.StateKey(inv.Environ, sessionmap.Store{StateDir: t.stateDir})
		if perr == nil {
			// A session that already has a map is attached: to this team
			// where it is (nothing to do), to this team on the backend it
			// left, or to another team. The prompt hook moves a session to
			// the backend its own team went to once the checkout is joined
			// there, which it now is (work item 327, ADR 0008); a Grok Build
			// session, whose prompt hook can say nothing, is not moved, and
			// neither is a session that registered in another checkout: a
			// session moves with its own checkout and no other. A
			// session on ANOTHER team stays: the prompt hook only registers
			// an unmapped session, and a SessionStart that fires again in
			// the same process continues the session its map names, so
			// only a new process moves it: a new session, or this one
			// exited and resumed. A plugin reload is not one (work item
			// 289: it ran no start hook in the cut-over of 2026-11-13).
			if m, merr := config.Session(inv.Environ, t.stateDir); merr == nil {
				switch {
				case m.TeamRef != f.TeamRef:
					return writeLines(inv.Out, head+"; this session stays on team \""+nameLine(m.TeamName)+"\" until you start a new session or exit and resume this one")
				case m.TeamKey == teamstore.Key(f.Adapter, f.URL, f.TeamRef) && did != didJoin && did != didReconsent:
					// The backend closed this session with the membership (work
					// item 721). Its watcher, which the next prompt starts, opens
					// it again under the id it had, with its line and what it was
					// told to hold; its map leads there and stays. What the
					// watcher said when the membership ended, to join again, is
					// done. A session with no watcher is opened only by a start,
					// and so is one of a member the backend made anew: the closed
					// one is not that member's.
					if derr := notice.Drop(notice.Path(t.stateDir, pid), notice.TopicWatcher); derr != nil {
						inv.logger().Debug("the watcher's notice was not removed", adapterlog.Err(derr))
					}
					if did == didRejoinAnew || (m.SocketPath == "" && !config.Host(m.Harness).Pointed()) {
						return writeLines(inv.Out, head+"; the backend closed this session with the membership: start a new session, or exit and resume this one")
					}
					return writeLines(inv.Out, head+"; this session attaches at your next prompt")
				case m.TeamKey == teamstore.Key(f.Adapter, f.URL, f.TeamRef):
					return writeLines(inv.Out, head+"; this session is already attached to it")
				case config.HostOf(inv.Environ).StaysOnMove():
					return writeLines(inv.Out, head+"; this session stays on the backend the team left until you start a new session or exit and resume this one")
				case m.Checkout != "" && m.Checkout != canon:
					return writeLines(inv.Out, head+"; this session was started in another checkout and stays where it is: a session moves with the checkout it was started in")
				}
				// A registration there that failed a moment ago must not hold
				// the next prompt back.
				_ = os.Remove(config.RegisterRetryStamp(t.stateDir, pid))
				return writeLines(inv.Out, head+"; this session moves there at your next prompt")
			}
			// The prompt hook re-registers an unmapped session once a
			// minute (P5-18); without its stamp the very next prompt
			// attaches this one.
			_ = os.Remove(config.RegisterRetryStamp(t.stateDir, pid))
		}
		return writeLines(inv.Out, head+"; this session attaches at your next prompt")
	}
	when := "on their next start"
	if did == didRejoin {
		when = "at their next prompt or start"
	}
	return writeLines(inv.Out, did+" team \""+name+"\" ("+sanitizeID(f.TeamRef)+"); sessions in this checkout attach "+when)
}

// joinSecret is the secret of a first join or a cross-team re-point: from
// --secret-file when given — the only source inside a session, where
// stdin is /dev/null and nothing can be typed — else the no-echo read at
// the terminal. The file is the one `team create` wrote and the
// administrator sent; its first line, trimmed, is the secret. Brigade
// checks WHERE the file is (teamJoin: outside the repository) and nothing
// about its mode or owner (owner ruling 4, 2026-09-08): where a member
// keeps it is theirs. The refusal for a session that omits the flag says
// so and never asks for the secret itself.
func (inv Invocation) joinSecret(secretFile string) (string, error) {
	if secretFile == "" {
		if inv.inSession() {
			return "", usage("team join inside a session needs --secret-file <path>: save the secret file your administrator sent you outside this project, then run this again — never paste the secret into the chat")
		}
		return inv.readSecret()
	}
	data, err := readSecretFile(secretFile)
	if err != nil {
		return "", secretFileUnreadable(err)
	}
	first, _, _ := strings.Cut(string(data), "\n")
	return strings.TrimSpace(first), nil
}

// maxSecretFileBytes bounds what joinSecret reads: a secret file is one
// short line, and anything past this is not one.
const maxSecretFileBytes = 64 << 10

// readSecretFile reads path, following symlinks, up to maxSecretFileBytes.
func readSecretFile(path string) ([]byte, error) {
	f, err := os.Open(path) //nolint:gosec // G304: the member's own --secret-file, named on their own argv
	if err != nil {
		return nil, err
	}
	defer func() { _ = f.Close() }()
	data, err := io.ReadAll(io.LimitReader(f, maxSecretFileBytes+1))
	if err != nil {
		return nil, err
	}
	if len(data) > maxSecretFileBytes {
		return nil, errSecretFileTooLarge
	}
	return data, nil
}

// errSecretFileTooLarge is readSecretFile's refusal of a file that is not
// a secret file; secretFileUnreadable names it.
var errSecretFileTooLarge = errors.New("secret file too large")

// secretFileUnreadable maps a --secret-file read failure to a fixed
// message: a missing file, a file too large to be a secret file, and any
// other I/O failure (a directory, a permission denied). The file's
// contents are never part of any message.
func secretFileUnreadable(err error) error {
	if errors.Is(err, errSecretFileTooLarge) {
		return &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: "the file named by --secret-file is not a secret file (larger than 64 KiB)",
			Details: map[string]string{"reason": "secret_file_too_large"},
		}
	}
	if errors.Is(err, fs.ErrNotExist) {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "the file named by --secret-file does not exist",
			Details: map[string]string{"reason": "secret_file_missing"},
		}
	}
	return &protocol.Error{
		Code:    protocol.CodeConfig,
		Message: "the file named by --secret-file could not be read",
		Details: map[string]string{"reason": "secret_file_unreadable"},
	}
}

// storeDir is the config directory a store READER uses: the shell's outside
// a session; inside one, the map's when the session is attached, else the
// start facts' (an in-session create or join just happened, or SessionStart
// failed), else the XDG default. Writers (create, join) go through
// dialectTarget, which insists on the start facts.
func (inv Invocation) storeDir() (string, error) {
	configDir, err := config.BrigadeConfigDir(inv.Environ)
	if err != nil || !inv.inSession() {
		return configDir, err
	}
	stateDir, err := config.BrigadeStateDir(inv.Environ)
	if err != nil {
		return "", err
	}
	if m, merr := config.Session(inv.Environ, stateDir); merr == nil {
		return m.ConfigDir, nil
	}
	if facts, ferr := inv.startFacts(stateDir); ferr == nil {
		return facts.ConfigDir, nil
	}
	return configDir, nil
}

// startFacts reads what SessionStart recorded for this session (P7-11):
// above all the store the hooks use, which the config_dir option names
// and which never reaches the shell tool's environment. A session without
// the file cannot know where to write and refuses rather than guess. The
// facts are filed under the session's key — CLAUDE_PID, or on Muse Code
// and Codex CLI the key the start pointer names (card 116: the model's
// shell there knows the native id, not the key).
func (inv Invocation) startFacts(stateDir string) (*sessionmap.StartFacts, error) {
	store := sessionmap.Store{StateDir: stateDir}
	pid, err := config.StateKey(inv.Environ, store)
	if err != nil {
		return nil, err
	}
	facts, err := store.ReadStart(pid)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "this session has no start facts (the SessionStart hook did not run, or the plugin was enabled mid-session), so the store to write is unknown; run /reload-plugins, then run this again",
			Details: map[string]string{"reason": config.ReasonNotRegistered},
		}
	}
	return facts, err
}

// dialectTarget builds a terminal target for an adapter NAME (the repo
// file's dialect or --adapter): resolution is strictly user-side —
// adapters.json by name, the bundled adapter for "supabase" — through
// the existing option-spec parser; an unknown name refuses here, at join
// time, never execution (review low fix 6).
func (inv Invocation) dialectTarget(adapterName, key string) (*target, error) {
	configDir, err := config.BrigadeConfigDir(inv.Environ)
	if err != nil {
		return nil, err
	}
	stateDir, err := config.BrigadeStateDir(inv.Environ)
	if err != nil {
		return nil, err
	}
	if inv.inSession() {
		// Inside a session the environment cannot say where the store is
		// (BRIGADE_* is ignored and the config_dir option never reaches the
		// Bash tool): the start facts SessionStart wrote carry the resolved
		// directory, joined or not (P7-11).
		facts, ferr := inv.startFacts(stateDir)
		if ferr != nil {
			return nil, ferr
		}
		configDir = facts.ConfigDir
	}
	ad, err := config.ResolveAdapter(config.Options{}, configDir, adapterName)
	if err != nil {
		return nil, err
	}
	t := &target{profile: key, configDir: configDir, stateDir: stateDir, adapter: ad, defaultAdapter: ad}
	t.client = inv.client(t)
	return t, nil
}

// requireToplevel answers the enclosing repository toplevel or refuses:
// outside any checkout there is nowhere a repo file could ever be
// discovered (correction 7).
func (inv Invocation) requireToplevel(cmd string) (string, error) {
	top, ok := teamfile.Toplevel(inv.mustGetwd())
	if !ok {
		return "", &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: cmd + " runs inside a project checkout: the team file lives at the repository toplevel, and there is none here",
			Details: map[string]string{"reason": "no_repository"},
		}
	}
	return top, nil
}

// --- the small seams -----------------------------------------------------

// mustGetwd is the working directory through the seam.
func (inv Invocation) mustGetwd() string {
	if inv.Deps.Getwd != nil {
		if d, err := inv.Deps.Getwd(); err == nil {
			return d
		}
	}
	d, err := osGetwd()
	if err != nil {
		return "."
	}
	return d
}

// lstat is os.Lstat through a seam-free helper (create's existing-file
// probe needs no injection: the txtar tests use real directories).
func (inv Invocation) lstat(path string) (fs.FileInfo, error) {
	return osLstat(path)
}

// readSecret reads the join secret without echo, through the seam.
func (inv Invocation) readSecret() (string, error) {
	if inv.Deps.ReadSecret != nil {
		s, err := inv.Deps.ReadSecret()
		return strings.TrimSpace(s), err
	}
	return readSecretTerminal(inv.Err)
}

// confirm prints prompt and reads a y/N answer, through the seam.
func (inv Invocation) confirm(prompt string) (bool, error) {
	if inv.Deps.Confirm != nil {
		return inv.Deps.Confirm(prompt)
	}
	if _, err := io.WriteString(inv.Err, prompt); err != nil {
		return false, err
	}
	line, err := readLine(inv.In)
	if err != nil {
		return false, err
	}
	answer := strings.ToLower(strings.TrimSpace(line))
	return answer == "y" || answer == "yes", nil
}

// promptLine prints prompt on stderr and reads one echoed line.
func (inv Invocation) promptLine(prompt string) (string, error) {
	if inv.Deps.PromptLine != nil {
		return inv.Deps.PromptLine(prompt)
	}
	if _, err := io.WriteString(inv.Err, prompt); err != nil {
		return "", err
	}
	return readLine(inv.In)
}

// readLine reads one newline-terminated line from r, byte-wise (no
// buffering that could swallow a later reader's input).
func readLine(r io.Reader) (string, error) {
	var b strings.Builder
	buf := make([]byte, 1)
	for {
		n, err := r.Read(buf)
		if n > 0 {
			if buf[0] == '\n' {
				return strings.TrimSuffix(b.String(), "\r"), nil
			}
			b.WriteByte(buf[0])
		}
		if err != nil {
			if errors.Is(err, io.EOF) && b.Len() > 0 {
				return b.String(), nil
			}
			return "", err
		}
	}
}

// hostOf shows a URL as its host for human lines: teammove.Host, the one
// rule for every line and flag that names a backend by its host.
func hostOf(raw string) string { return teammove.Host(raw) }

// protocolMismatch is the failure of an adapter answer this build cannot
// read on the captured create/join path.
func protocolMismatch(message string) *protocol.Error {
	return &protocol.Error{
		Code:    protocol.CodeProtocolMismatch,
		Message: message,
		Details: map[string]string{"reason": "bad_result"},
	}
}

// teamList implements `brigade team list`: the store rendered humanly —
// team, host, principal, pinned checkouts — plus the orphan prune.
func (inv Invocation) teamList() error {
	configDir, err := inv.storeDir()
	if err != nil {
		return err
	}
	if removed, err := write.PruneOrphans(configDir, orphanMaxAge, inv.Deps.now()); err == nil && len(removed) > 0 {
		inv.logger().Debug("pruned orphaned create directories", "count", len(removed))
	}
	entries, keys, err := listBindings(configDir)
	if err != nil {
		return err
	}
	if len(entries) == 0 {
		return writeLines(inv.Out, "no teams joined on this machine; run `brigade team join` inside a project")
	}
	pins, _ := readAllPins(configDir)
	lines := make([]string, 0, len(entries))
	for i, b := range entries {
		var checkouts []string
		for dir, p := range pins {
			if p.TeamRef == b.TeamRef && p.URL == b.URL {
				checkouts = append(checkouts, dir)
			}
		}
		line := columns(
			"team \""+protocol.SanitizeName(b.TeamName)+"\"",
			sanitizeID(b.TeamRef),
			hostOf(b.URL),
			"principal="+idLine(b.PrincipalRef),
			"key="+keys[i],
		)
		if len(checkouts) > 0 {
			line += "  checkouts: " + strings.Join(checkouts, ", ")
		}
		lines = append(lines, line)
	}
	return writeLines(inv.Out, lines...)
}

// listBindings loads every team.json under teams/, skipping tmp-* dirs.
func listBindings(configDir string) ([]*adapterkit.Profile, []string, error) {
	dirs, err := osReadDir(filepath.Join(configDir, "teams"))
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil, nil
	}
	if err != nil {
		return nil, nil, fmt.Errorf("commands: list teams: %w", err)
	}
	var out []*adapterkit.Profile
	var keys []string
	for _, d := range dirs {
		if !d.IsDir() || strings.HasPrefix(d.Name(), "tmp-") {
			continue
		}
		p, err := adapterkit.LoadProfile(configDir, d.Name())
		if err != nil || p.TeamRef == "" {
			continue
		}
		out = append(out, p)
		keys = append(keys, d.Name())
	}
	return out, keys, nil
}

// readAllPins loads the pin map for `team list`'s checkout column.
func readAllPins(configDir string) (map[string]teamstore.Pin, error) {
	data, err := adapterkit.ReadStrict(teamstore.PinsPath(configDir))
	if err != nil {
		return nil, err
	}
	var pins teamstore.PinsFile
	if err := json.Unmarshal(data, &pins); err != nil {
		return nil, err
	}
	return pins.Projects, nil
}

// passThroughProfileVerb drives the adapter's frozen profile verbs —
// status, reset, revoke-credentials — under the resolved team key: the
// --profile bridge wins when given (P7-7 deletes it), else the pin
// chain of resolveTeamKey.
func (inv Invocation) passThroughProfileVerb(verb string, raw rawArgs) error {
	key, err := inv.resolveTeamKey(raw.Team)
	if err != nil {
		return err
	}
	// The resolved key IS the target; the pass-through must not resolve
	// the --team flag a second time.
	raw.Team = ""
	t, terr := inv.terminalTarget(key, true)
	if terr != nil {
		return terr
	}
	return inv.spawnThrough(t, "profile", verb, raw.Rest, nil)
}

// resolveTeamKey is the terminal resolution chain (P7-5): an explicit
// --team beats everything and loses to nothing; else the cwd's pin
// governs in a checkout; else the sole local team; an ambiguous store
// REFUSES — the harness never guesses a team. An empty store answers
// the legacy "default" so a machine with no teams behaves as before
// (the adapter's own unconfigured answer does the talking).
func (inv Invocation) resolveTeamKey(teamFlag string) (string, error) {
	configDir, err := inv.storeDir()
	if err != nil {
		return "", err
	}
	return resolveTeamKeyIn(configDir, teamFlag, inv.mustGetwd())
}

// resolveTeamKeyIn is resolveTeamKey against explicit inputs, the unit
// the precedence tests pin (written against this bridge-free chain, so
// P7-7's bridge deletion cannot orphan them).
func resolveTeamKeyIn(configDir, teamFlag, cwd string) (string, error) {
	bindings, keys, err := listBindings(configDir)
	if err != nil {
		return "", err
	}
	if teamFlag != "" {
		var matches []string
		for i, b := range bindings {
			if matchesTeam(b, teamFlag) {
				matches = append(matches, keys[i])
			}
		}
		switch len(matches) {
		case 1:
			return matches[0], nil
		case 0:
			return "", &protocol.Error{
				Code:    protocol.CodeConfig,
				Message: "no local team matches --team; `brigade team list` shows what this machine has joined",
				Details: map[string]string{"reason": "team_unknown"},
			}
		default:
			return "", &protocol.Error{
				Code:    protocol.CodeConfig,
				Message: "more than one local team matches --team; use the team_ref instead of the name",
				Details: map[string]string{"reason": "team_ambiguous"},
			}
		}
	}
	if top, ok := teamfile.Toplevel(cwd); ok {
		dir := top
		if path, found := teamfile.Discover(cwd); found {
			dir = filepath.Dir(path)
		}
		if canon, cerr := teamfile.Canonicalize(dir); cerr == nil {
			if pin, found, perr := teamstore.LookupPin(configDir, canon); perr == nil && found {
				return teamstore.Key(pin.Adapter, pin.URL, pin.TeamRef), nil
			}
		}
	}
	switch len(keys) {
	case 0:
		return adapterkit.DefaultProfileName, nil
	case 1:
		return keys[0], nil
	}
	return "", &protocol.Error{
		Code:    protocol.CodeConfig,
		Message: "this machine has joined several teams and this directory pins none; pass --team <ref-or-name>",
		Details: map[string]string{"reason": "team_ambiguous"},
	}
}

// The os seams the tests never need to fake: the repo-file commands run
// against real directories in every test (txtar and unit alike).
var (
	osGetwd   = os.Getwd
	osLstat   = os.Lstat
	osReadDir = os.ReadDir
)

// readSecretTerminal is the production secret reader: the no-echo prompt
// on stderr, the secret from the real terminal, never argv and never
// echoed — the same discipline the adapter's own prompt uses.
func readSecretTerminal(errW io.Writer) (string, error) {
	if _, err := io.WriteString(errW, "join secret (not echoed): "); err != nil {
		return "", err
	}
	b, err := term.ReadPassword(int(os.Stdin.Fd()))
	_, _ = io.WriteString(errW, "\n")
	if err != nil {
		return "", err
	}
	return strings.TrimSpace(string(b)), nil
}

// bindingAdapterName answers the dialect a team key's binding names, ""
// (the bundled adapter) when there is no binding to ask.
func bindingAdapterName(configDir, key string) string {
	p, err := adapterkit.LoadProfile(configDir, key)
	if err != nil {
		return ""
	}
	return p.Adapter
}
