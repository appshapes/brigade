package hook

import (
	"context"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"fmt"
	"net"
	"net/http"
	"path/filepath"
	"time"

	"github.com/coder/websocket"

	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/procutil"
)

// Decode only fields needed to establish local identity and consent. Never
// log daemon responses (even errors) or request history or a thread list.
type footerConfig struct {
	Projects map[string]struct {
		Trust string `json:"trust_level"`
	} `json:"projects"`
	TUI struct {
		Provider struct {
			Server string `json:"server"`
			Tool   string `json:"tool"`
		} `json:"status_line_provider"`
	} `json:"tui"`
}

func (c footerConfig) allows(cwd string) bool {
	p := c.TUI.Provider
	return c.Projects[cwd].Trust == "trusted" && p.Server == "brigade_status" && p.Tool == "footer"
}

type footerSettings struct {
	Config footerConfig `json:"config"`
	Layers []struct {
		Name struct {
			Type string `json:"type"`
			File string `json:"file"`
		} `json:"name"`
		Disabled *string      `json:"disabledReason"`
		Config   footerConfig `json:"config"`
	} `json:"layers"`
}

func (s footerSettings) allows(home, cwd string) bool {
	if !s.Config.allows(cwd) {
		return false
	}
	for _, l := range s.Layers {
		if l.Name.Type == "user" && l.Name.File == filepath.Join(home, "config.toml") && l.Disabled == nil && l.Config.allows(cwd) {
			return true
		}
	}
	return false
}

type footerIdentity struct {
	ID         string `json:"id"`
	Cwd        string `json:"cwd"`
	Originator string `json:"originator"`
	Source     string `json:"threadSource"`
	Direct     bool   `json:"canAcceptDirectInput"`
	Status     struct {
		Type string `json:"type"`
	} `json:"status"`
	Environments []struct {
		ID  string `json:"environmentId"`
		Cwd string `json:"cwd"`
	} `json:"environments"`
}

func (i footerIdentity) matches(t footerThread) bool {
	return i.ID == t.ID && i.Cwd == t.Workspace.Cwd && i.Originator == "codex-tui" && i.Source == "user" && i.Direct && i.Status.Type == "idle" && len(i.Environments) == 1 && i.Environments[0].ID == "local" && i.Environments[0].Cwd == i.Cwd
}

type footerHook struct {
	Event   string  `json:"eventName"`
	Plugin  string  `json:"pluginId"`
	Source  string  `json:"source"`
	Path    string  `json:"sourcePath"`
	Enabled bool    `json:"enabled"`
	Trust   string  `json:"trustStatus"`
	Handler string  `json:"handlerType"`
	Command string  `json:"command"`
	Matcher *string `json:"matcher"`
}
type footerHooks struct {
	Data []struct {
		Cwd      string           `json:"cwd"`
		Hooks    []footerHook     `json:"hooks"`
		Errors   []jsontext.Value `json:"errors"`
		Warnings []string         `json:"warnings"`
	} `json:"data"`
}

func (h footerHooks) root(home, cwd string) string {
	if len(h.Data) != 1 || h.Data[0].Cwd != cwd || len(h.Data[0].Errors) != 0 || len(h.Data[0].Warnings) != 0 {
		return ""
	}
	want := map[string]string{"sessionStart": "session-start", "userPromptSubmit": "prompt", "sessionEnd": "session-end"}
	base := filepath.Join(home, "plugins", "cache", "brigade", "brigade")
	root := ""
	for _, v := range h.Data[0].Hooks {
		if v.Plugin != "brigade@brigade" {
			continue
		}
		sub, ok := want[v.Event]
		if !ok || v.Source != "plugin" || !v.Enabled || v.Trust != "trusted" || v.Handler != "command" || v.Matcher != nil {
			return ""
		}
		dir := filepath.Dir(filepath.Dir(v.Path))
		if filepath.Dir(dir) != base || v.Path != filepath.Join(dir, "hooks", "hooks.json") || (root != "" && dir != root) {
			return ""
		}
		if v.Command != fmt.Sprintf(`"%s/bin/brigade" hook %s --host codex --plugin-root "%s"`, dir, sub, dir) {
			return ""
		}
		root = dir
		delete(want, v.Event)
	}
	if len(want) != 0 {
		return ""
	}
	return root
}

type footerRPC struct {
	c   *websocket.Conn
	seq int
}

func (r *footerRPC) call(ctx context.Context, method string, params any, out any) bool {
	r.seq++
	req := map[string]any{"jsonrpc": "2.0", "method": method, "params": params}
	if out != nil {
		req["id"] = r.seq
	}
	b, err := json.Marshal(req)
	if err != nil || r.c.Write(ctx, websocket.MessageText, b) != nil {
		return false
	}
	if out == nil {
		return true
	}
	for {
		kind, data, e := r.c.Read(ctx)
		if e != nil || kind != websocket.MessageText {
			return false
		}
		var msg struct {
			ID     *int           `json:"id"`
			Result jsontext.Value `json:"result"`
			Error  jsontext.Value `json:"error"`
		}
		if json.Unmarshal(data, &msg) != nil {
			return false
		}
		if msg.ID == nil {
			continue
		}
		return *msg.ID == r.seq && len(msg.Error) == 0 && msg.Result.Kind() == '{' && json.Unmarshal(msg.Result, out) == nil
	}
}

// Connect only to the provider parent's local control socket. No proxy,
// redirect, remote fallback, thread/resume or implicit daemon start.
func verifiedCodex(parent context.Context, home string, pid int, t footerThread, host config.Host) string {
	info, err := procutil.Lookup(pid)
	if err != nil || !info.Exists || info.Zombie || info.Foreign || !host.KnownProcess(info.Command) {
		return ""
	}
	ctx, cancel := context.WithTimeout(parent, 4*time.Second)
	defer cancel()
	socket := filepath.Join(home, "app-server-control", "app-server-control.sock")
	tr := &http.Transport{DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
		return dialCodex(ctx, socket, pid)
	}}
	defer tr.CloseIdleConnections()
	client := &http.Client{Transport: tr, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	conn, resp, err := websocket.Dial(ctx, "ws://localhost/", &websocket.DialOptions{HTTPClient: client})
	if resp != nil && resp.Body != nil {
		_ = resp.Body.Close()
	}
	if err != nil {
		return ""
	}
	defer func() { _ = conn.CloseNow() }()
	conn.SetReadLimit(4 << 20)
	rpc := footerRPC{c: conn}
	type obj = map[string]any
	init := obj{"clientInfo": obj{"name": "brigade-status", "version": "1"}, "capabilities": obj{"experimentalApi": true, "optOutNotificationMethods": []string{"thread/started", "thread/status/changed", "thread/closed"}}}
	var settings footerSettings
	var read struct {
		Thread footerIdentity `json:"thread"`
	}
	var hooks footerHooks
	cwd := t.Workspace.Cwd
	if !rpc.call(ctx, "initialize", init, &struct{}{}) || !rpc.call(ctx, "initialized", obj{}, nil) ||
		!rpc.call(ctx, "thread/read", obj{"threadId": t.ID, "includeTurns": false}, &read) || !read.Thread.matches(t) ||
		!rpc.call(ctx, "config/read", obj{"includeLayers": true, "excludeOrigins": true}, &settings) || !settings.allows(home, cwd) ||
		!rpc.call(ctx, "hooks/list", obj{"threadId": t.ID}, &hooks) {
		return ""
	}
	return hooks.root(home, cwd)
}
