package config

import (
	"encoding/json/v2"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
)

// A host whose plugin manifest runs no `userConfig` — Muse Code (its
// diagnostics call the member "unsupported behavior": it installs but
// stays inactive; card 88) and Codex CLI (whose plugins have no option
// mechanism at all; card 107) — gets its options from a file Brigade owns:
// ${configDir}/<host>-options.json, a JSON object whose keys are the option
// names of plugin/.claude-plugin/plugin.json's userConfig and whose values
// are strings, booleans or numbers. The hook reads it once per run and
// turns each known key into the CLAUDE_PLUGIN_OPTION_<KEY> entry
// ParseOptions already understands, so every host shares one parser and
// one set of defaults. The file is found under the config directory the
// environment resolves without the file's own say (such a hook gets HOME
// and no XDG_*, so that is HOME/.config/brigade); `config_dir` inside it
// then relocates the credential store exactly as the Claude option does.
const (
	// MuseOptionsFile and CodexOptionsFile are the files' names under the
	// config directory; OptionsFile picks by host.
	MuseOptionsFile  = "muse-options.json"
	CodexOptionsFile = "codex-options.json"
	GrokOptionsFile  = "grok-options.json"
	// AntigravityOptionsFile is Antigravity CLI's (work item 532).
	AntigravityOptionsFile = "antigravity-options.json"
	// MaxOptionsFileBytes bounds what is read of the file.
	MaxOptionsFileBytes = 64 << 10
)

// OptionsFile is the options file's name for a host that reads one, ""
// for Claude Code (whose options arrive as CLAUDE_PLUGIN_OPTION_*) and for
// a terminal.
func OptionsFile(host Host) string { return host.row().optionsFile }

// WarnOptionsUnusable is the one line the hook prints when the file at
// path exists but cannot be used; the defaults then apply. Fixed text plus
// the file's own name: the file's content is never echoed.
func WarnOptionsUnusable(path string) string {
	return "Brigade: " + filepath.Base(path) + " is not a JSON object of option names to values; the defaults apply for this session."
}

// WarnAntigravityWakeUnusable says what an options file that cannot be used
// means for idle wake, whose default (on) does not apply then: it is off
// (work item 533).
func WarnAntigravityWakeUnusable(path string) string {
	return "Brigade: " + filepath.Base(path) + " is not a JSON object of option names to values; idle wake is off for this session."
}

// optionsFileKeys are the userConfig option names the file may set, each
// mapped to the environment variable ParseOptions reads for it. A key not
// listed is ignored, so a typo costs nothing but its effect.
var optionsFileKeys = map[string]string{
	"config_dir":             OptionConfigDir,
	"adapter_command":        OptionAdapterCommand,
	"team_inbound":           OptionTeamInbound,
	"share_workspace_label":  OptionShareWorkspaceLabel,
	"share_doing":            OptionShareDoing,
	"workspace_label":        OptionWorkspaceLabel,
	"poll_on_prompt":         OptionPollOnPrompt,
	"frame":                  OptionFrame,
	"frame_file":             OptionFrameFile,
	"label":                  OptionLabel,
	"sync":                   OptionSync,
	"message_sound":          OptionMessageSound,
	"message_notification":   OptionMessageNotification,
	"message_interval":       OptionMessageInterval,
	"claude_inbound_setting": OptionClaudeInboundSetting,
	// The end-of-turn ask (work item 439): Grok Build's Stop hook makes
	// it, and a host with no Stop hook carries it at the next prompt, so
	// a member of a host that reads this file turns it off here.
	"status":               OptionStatus,
	"follow_team_move":     OptionFollowTeamMove,
	"team_move_in_session": OptionTeamMoveInSession,
	// Grok Build's own (work item 377, ADR 0021): no userConfig option of
	// the Claude Code plugin has this name, and no other host reads it.
	"grok_strict": OptionGrokStrict,
	// Antigravity CLI's own (work item 533): no userConfig option of the
	// Claude Code plugin has this name, and no other host reads it.
	"antigravity_wake": OptionAntigravityWake,
}

// OptionsPath is the options file's path for environ: the host's file
// under the config directory adapterkit resolves through Trusted
// (BRIGADE_CONFIG_DIR is stripped inside a session, so HOME/.config/brigade
// in such a hook). "" with no error for a host that reads no file.
func OptionsPath(environ []string) (string, error) {
	name := OptionsFile(HostOf(environ))
	if name == "" {
		return "", nil
	}
	dir, err := adapterkit.ConfigDir(Trusted(environ))
	if err != nil {
		return "", err
	}
	return filepath.Join(dir, name), nil
}

// OptionsEnviron returns environ with one CLAUDE_PLUGIN_OPTION_* entry
// appended per known key of the options file at path, read through
// readFile. A missing file is the defaults with no warning; a file that is
// not a JSON object, or is over MaxOptionsFileBytes, is the defaults with
// WarnOptionsUnusable(path) as the warning. A value that is a string, a
// boolean or a number is rendered as its text; any other value (an object,
// an array, null) is skipped. Appended, not prepended, because
// adapterkit.Getenv takes the LAST occurrence.
func OptionsEnviron(environ []string, path string, readFile func(string) ([]byte, error)) ([]string, string) {
	if HostOf(environ).row().ownOptions {
		// Grok has its own options file. Inherited Claude plugin options
		// must not become defaults when that file omits a key or is absent.
		clean := make([]string, 0, len(environ))
		for _, entry := range environ {
			if !strings.HasPrefix(entry, "CLAUDE_PLUGIN_OPTION_") {
				clean = append(clean, entry)
			}
		}
		environ = clean
	}
	data, err := readFile(path)
	if err != nil {
		return environ, ""
	}
	if len(data) > MaxOptionsFileBytes {
		return environ, WarnOptionsUnusable(path)
	}
	var raw map[string]any
	if err := json.Unmarshal(data, &raw); err != nil || raw == nil {
		return environ, WarnOptionsUnusable(path)
	}
	out := append([]string{}, environ...)
	for key, variable := range optionsFileKeys {
		v, ok := raw[key]
		if !ok {
			continue
		}
		text, ok := optionText(v)
		if !ok {
			continue
		}
		out = append(out, variable+"="+text)
	}
	return out, ""
}

// AntigravityWakeEnabled resolves whether an Antigravity CLI session may
// request or run `brigade inbox wake` from antigravity-options.json (work
// item 533). A missing file or a valid JSON object without the key (or with
// "on") returns (true, ""). "off" returns (false, ""). Any other value of
// `antigravity_wake` (including non-scalar JSON values such as null, arrays,
// or objects), an unreadable existing file, an oversized file, or invalid
// JSON (such as unquoted `off`) fails closed to false with a fixed warning
// that never echoes the file's content.
func AntigravityWakeEnabled(environ []string, readFile func(string) ([]byte, error)) (bool, string) {
	path, err := OptionsPath(environ)
	if err != nil || path == "" || readFile == nil {
		return false, "Brigade: the Antigravity options file could not be resolved; idle wake is off for this session."
	}
	data, err := readFile(path)
	if err != nil {
		// A link whose target is gone reads as "not there" too, and the
		// file behind it may say off.
		if _, lerr := os.Lstat(path); errors.Is(err, fs.ErrNotExist) && errors.Is(lerr, fs.ErrNotExist) {
			return true, ""
		}
		return false, "Brigade: " + filepath.Base(path) + " could not be read; idle wake is off for this session."
	}
	if len(data) > MaxOptionsFileBytes {
		return false, WarnAntigravityWakeUnusable(path)
	}
	var raw map[string]any
	if err := json.Unmarshal(data, &raw); err != nil || raw == nil {
		return false, WarnAntigravityWakeUnusable(path)
	}
	v, ok := raw["antigravity_wake"]
	if !ok {
		return true, ""
	}
	text, ok := optionText(v)
	if !ok || text == "" {
		return false, WarnAntigravityWakeInvalid
	}
	return ParseAntigravityWake(text)
}

// optionText renders a JSON value as an option's text: a string as itself
// (trimmed), a boolean as true/false, a number as its shortest decimal.
func optionText(v any) (string, bool) {
	switch x := v.(type) {
	case string:
		return strings.TrimSpace(x), true
	case bool:
		return strconv.FormatBool(x), true
	case float64:
		return strconv.FormatFloat(x, 'f', -1, 64), true
	}
	return "", false
}
