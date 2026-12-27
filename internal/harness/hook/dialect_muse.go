package hook

import (
	"path/filepath"
	"slices"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
)

// monitor is Muse Code's dialect (config.DialectMonitor; card 88): the
// documents are Claude Code's in shape, and what the hook prints is capped
// in bytes as well as in characters. The rest is the plain form. The line
// that tells the model to arm its monitor is no part of it: that line
// says how a message arrives, and goes by the host's delivery.
type monitor struct{ plugin }

func (monitor) byteCap() int { return museByteCap }

// armStop is Muse Code's Stop hook (work item 679, ADR 0088): at the end of
// the first turn it asks the model, once for each Muse process, conversation
// and Brigade session, for the monitor a team message arrives through. Whether one runs
// is not known here (the follower may write nothing, inbox_follow.go), so
// the ask leaves that to the model, which sees its own monitors.
//
// Nothing is asked in a session that takes no messages now, at the Stop of a
// turn a Stop answer continued, or where nobody sits at the session: the
// answer to the ask would take the place of what `muse exec` prints.
func (r *run) armStop(f facts, in input, m *sessionmap.ByPID) {
	if in.stopActive() || in.SessionID == "" || m.ClaudeSessionID != in.SessionID || m.BrigadeSessionID == "" ||
		m.Inbound != "accept" || m.InboundRequest != "" {
		return
	}
	path, stamp := armAskStampPath(f.stateDir, f.pid), in.SessionID+" "+m.BrigadeSessionID
	if data, err := adapterkit.ReadStrict(path); err == nil && strings.TrimSpace(string(data)) == stamp {
		return
	}
	args, err := r.deps.Args(f.pid)
	if err != nil {
		r.log.Debug("stop: the host's arguments could not be read; no monitor asked for", log.Err(err))
		return
	}
	if !museInteractive(args) {
		return
	}
	// Stamped before it is said: an ask that cannot be recorded would come
	// back at every turn's end.
	if adapterkit.MkdirPrivate(filepath.Dir(path)) != nil || adapterkit.WriteAtomic(path, []byte(stamp+"\n")) != nil {
		r.log.Debug("stop: arm stamp not written; no monitor asked for")
		return
	}
	r.log.Info("stop: monitor asked for")
	r.emitBlock(armAskLine(r.commandName(f)))
}

// armAskStampPath is the arming ask's stamp for a Muse process: the
// conversation and the Brigade session it was asked in. A resumed session is
// a new process, a team move a new Brigade session, and `inbox follow` ends
// when the conversation's id changes: each needs a monitor of its own.
func armAskStampPath(stateDir string, pid int) string {
	return filepath.Join(stateDir, "state", strconv.Itoa(pid)+".arm-ask")
}

// museInteractive reports whether a Muse process with these arguments serves
// a session a person has open: the terminal starts `muse serve
// --per-run-startup-input …` and shows it, where `muse exec` runs its hooks
// itself (both measured on 1.5.5, macOS). Any other form is not known, and
// is asked nothing.
func museInteractive(args []string) bool {
	return len(args) > 2 && args[1] == "serve" && slices.Contains(args[2:], "--per-run-startup-input")
}
