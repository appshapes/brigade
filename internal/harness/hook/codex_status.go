package hook

import (
	"bufio"
	"context"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
)

// The optional provider has no team access at initialization. Codex can
// start it even when the person declines hook trust (decision 663).
const footerURI = "ui://brigade/status"

var codexUUID = regexp.MustCompile("^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")

type footerThread struct {
	ID        string `json:"id"`
	Workspace struct {
		Cwd string `json:"cwd"`
	} `json:"workspace"`
}
type footerRequest struct {
	ID     jsontext.Value `json:"id"`
	Method string         `json:"method"`
	Params struct {
		URI  string `json:"uri"`
		Meta struct {
			State struct {
				Thread footerThread `json:"thread"`
			} `json:"com.openai/codex-statusline-state"`
		} `json:"_meta"`
	} `json:"params"`
}

// Keep the rendering path independent of hook and backend latency. A
// resource read is a hint only. Never echo or log the supplied status data.
func codexStatus(streams cli.Streams, attach func(context.Context, footerThread)) int {
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	defer func() { cancel(); <-done }()
	pending := make(chan footerThread, 4)
	go func() {
		defer close(done)
		for ctx.Err() == nil {
			select {
			case <-ctx.Done():
				return
			case t := <-pending:
				attach(ctx, t)
			}
		}
	}()
	seen := make(map[string]bool)
	scan := bufio.NewScanner(streams.In)
	scan.Buffer(nil, 1<<20)
	for scan.Scan() {
		var req footerRequest
		if json.Unmarshal(scan.Bytes(), &req) != nil || len(req.ID) == 0 || len(req.ID) > 256 || (req.ID.Kind() != '0' && req.ID.Kind() != '"') {
			continue
		}
		result := footerResult(req)
		reply := map[string]any{"jsonrpc": "2.0", "id": req.ID}
		if result == nil {
			reply["error"] = map[string]any{"code": -32601, "message": "Method not found"}
		} else {
			reply["result"] = result
		}
		data, err := json.Marshal(reply)
		if err != nil {
			return 1
		}
		if _, err = streams.Out.Write(append(data, '\n')); err != nil {
			return 1
		}
		t := req.Params.Meta.State.Thread
		if req.Method == "resources/read" && req.Params.URI == footerURI && codexUUID.MatchString(t.ID) && filepath.IsAbs(t.Workspace.Cwd) && !seen[t.ID] && len(seen) < 256 {
			select {
			case pending <- t:
				seen[t.ID] = true
			default:
			}
		}
	}
	return 0
}

func footerResult(req footerRequest) any {
	type obj = map[string]any
	switch req.Method {
	case "initialize":
		return obj{"protocolVersion": "2025-06-18", "capabilities": obj{"tools": obj{}, "resources": obj{}}, "serverInfo": obj{"name": "brigade-status", "version": "1.0"}}
	case "ping":
		return obj{}
	case "tools/list":
		entry := obj{"type": "statusline", "resourceUri": footerURI}
		return obj{"tools": []obj{{"name": "footer", "title": "Brigade", "description": "Show the Brigade footer", "inputSchema": obj{"type": "object", "properties": obj{}}, "_meta": obj{"openai/ui": obj{"entrypoints": []obj{entry}}}}}}
	case "tools/call":
		return obj{"content": []obj{{"type": "text", "text": "Select Brigade in /statusline."}}}
	case "resources/list":
		return obj{"resources": []obj{{"name": "Brigade", "uri": footerURI, "mimeType": "application/json"}}}
	case "resources/templates/list":
		return obj{"resourceTemplates": []obj{}}
	case "resources/read":
		if req.Params.URI == footerURI {
			return obj{"contents": []obj{{"uri": footerURI, "mimeType": "application/json", "text": `{"type":"text","children":["Brigade · /status for session details"]}`}}}
		}
	}
	return nil
}

// SessionEnd replaces a private empty file. Its identity distinguishes
// an end during this attempt from an old end preceding a genuine resume.
func codexEndPath(f facts) string {
	return filepath.Join(f.stateDir, "state", "codex-"+strconv.Itoa(f.pid)+".end")
}

func codexEnd(f facts) os.FileInfo {
	if f.host.Dialect() != config.DialectThread {
		return nil
	}
	info, _ := os.Lstat(codexEndPath(f))
	return info
}

func (r *run) registrationGate(ctx context.Context, f facts, in input, before os.FileInfo, wait time.Duration) (func(), bool) {
	if deadline, ok := ctx.Deadline(); ok {
		wait = min(wait, time.Until(deadline))
	}
	release, ok := codexGate(f, wait)
	if !ok {
		return nil, false
	}
	if f.host.Dialect() != config.DialectThread {
		return release, true
	}
	ended := func() bool {
		after := codexEnd(f)
		return after != nil && (before == nil || !os.SameFile(before, after))
	}
	if ctx.Err() != nil || ended() {
		release()
		return nil, false
	}
	r.codexEnded = ended
	return func() {
		defer release()
		if ended() {
			in.Reason = "other"
			r.finishEnd(f, in)
		}
	}, true
}

// Serialize early registration and the ordinary hooks for the same key.
// The lock has a stable name even when a by-pid map is replaced or removed.
func codexGate(f facts, wait time.Duration) (func(), bool) {
	if f.host.Dialect() != config.DialectThread {
		return func() {}, true
	}
	dir := filepath.Join(f.stateDir, "state")
	if adapterkit.MkdirPrivate(dir) != nil {
		return nil, false
	}
	file, err := adapterkit.OpenNoFollow(filepath.Join(dir, "codex-"+strconv.Itoa(f.pid)+".lock"), os.O_RDWR|os.O_CREATE, 0600)
	if err != nil {
		return nil, false
	}
	info, err := file.Stat()
	if err == nil && info.Mode().IsRegular() && adapterkit.IsPrivate(info) {
		end := time.Now().Add(wait)
		for {
			err = adapterkit.TryLockFile(file)
			if err == nil {
				return func() { adapterkit.UnlockFile(file) }, true
			}
			if !adapterkit.LockWouldBlock(err) || time.Now().After(end) {
				break
			}
			time.Sleep(10 * time.Millisecond)
		}
	}
	_ = file.Close()
	return nil, false
}

// Adopt the host before resolving state. A Codex hook and its footer
// must both ignore inherited XDG overrides, including on resume.
func footerRun(t footerThread, env []string, deps Deps, host config.Host, home string) (*run, input, facts, error) {
	clean := adapterkit.ChildEnv(env, envCodexHome+"="+home)
	r := newRun(cli.Streams{Out: io.Discard, Err: io.Discard}, clean, deps.withDefaults(), hookArgs{sub: SubSessionStart, host: host, level: "warn"})
	in := input{SessionID: t.ID, Cwd: t.Workspace.Cwd, HookEventName: "SessionStart", Source: "startup"}
	if err := r.adoptHost(in); err != nil {
		return nil, in, facts{}, err
	}
	f, err := r.facts()
	return r, in, f, err
}

func attachCodex(ctx context.Context, t footerThread, env []string, deps Deps) {
	cwd, err := os.Getwd()
	if err != nil || cwd != t.Workspace.Cwd || !codexUUID.MatchString(t.ID) {
		return
	}
	hostType := config.HostOf([]string{config.CodexThreadIDVar + "=" + t.ID})
	home := hostType.HistoryRoot(env)
	if !filepath.IsAbs(home) || filepath.Clean(home) != home {
		return
	}
	host := os.Getppid()
	r, in, f, err := footerRun(t, env, deps, hostType, home)
	if err != nil || f.hostProcessPID != host {
		return
	}
	before := codexEnd(f)
	root := verifiedCodex(ctx, home, host, t, hostType)
	if root == "" || ctx.Err() != nil || os.Getppid() != host {
		return
	}
	r.args.pluginRoot = root
	f.pluginRoot, f.pluginBin = root, pluginBin(root)
	release, ok := r.registrationGate(ctx, f, in, before, 0)
	if !ok {
		return
	}
	defer release()
	// If the ordinary hook won the race, it owns the session. Never replace
	// another thread, including on a collision of the derived numeric keys.
	m, err := (sessionmap.Store{StateDir: f.stateDir}).ReadByPID(f.pid)
	if err == nil && (m.ClaudeSessionID != t.ID || m.HostProcessPID == host) {
		return
	}
	if err != nil && !errors.Is(err, os.ErrNotExist) {
		return
	}
	if ctx.Err() != nil || os.Getppid() != host {
		return
	}
	r.starting = true
	bounded, cancel := context.WithTimeout(ctx, codexConnectWithin)
	defer cancel()
	r.connect(bounded, f, in, r.deps.PidfileWait)
}
