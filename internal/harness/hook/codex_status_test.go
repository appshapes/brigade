package hook

import (
	"bufio"
	"context"
	"encoding/json/v2"
	"fmt"
	"io"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/cli"
)

func TestCodexFooterReadsOnlyTheSelectedResource(t *testing.T) {
	t.Parallel()
	in, w := io.Pipe()
	out, replies := io.Pipe()
	defer w.Close()
	defer out.Close()
	calls := make(chan footerThread, 4)
	done := make(chan struct{})
	go func() {
		defer close(done)
		codexStatus(cli.Streams{In: in, Out: replies, Err: io.Discard}, func(_ context.Context, v footerThread) { calls <- v })
	}()
	const id = "12345678-1234-1234-1234-123456789abc"
	dir := t.TempDir()
	cwd, err := json.Marshal(dir)
	if err != nil {
		t.Fatal(err)
	}
	scan := bufio.NewScanner(out)
	for _, method := range []string{"initialize", "tools/list", "resources/read", "resources/read", "ping"} {
		thread := id
		if method != "resources/read" {
			thread = "abcdefab" + id[8:]
		}
		if _, err := fmt.Fprintf(w, `{"id":1,"method":"%s","params":{"uri":"ui://brigade/status","_meta":{"com.openai/codex-statusline-state":{"account":"PRIVATE","thread":{"id":"%s","workspace":{"cwd":%s}}}}}}`+"\n", method, thread, cwd); err != nil {
			t.Fatal(err)
		}
		if !scan.Scan() || strings.Contains(scan.Text(), "PRIVATE") || strings.Contains(scan.Text(), id) || !strings.Contains(scan.Text(), `"result"`) {
			t.Fatal("bad footer response")
		}
	}
	select {
	case v := <-calls:
		if v.ID != id || v.Workspace.Cwd != dir {
			t.Fatal("wrong scope")
		}
	case <-time.After(30 * time.Second):
		t.Fatal("no attach")
	}
	_ = w.Close()
	<-done
	if len(calls) != 0 {
		t.Fatal("duplicate attach")
	}
}

func TestCodexFooterTrust(t *testing.T) {
	t.Parallel()
	home := t.TempDir()
	cwd := filepath.Join(home, "work")
	file := filepath.Join(home, "config.toml")
	var settings footerSettings
	config := fmt.Sprintf(`{"projects":{%q:{"trust_level":"trusted"}},"tui":{"status_line_provider":{"server":"brigade_status","tool":"footer"}}}`, filepath.ToSlash(cwd))
	raw := fmt.Sprintf(`{"config":%s,"layers":[{"name":{"type":"user","file":%q},"config":%s}]}`, config, file, config)
	cwd = filepath.ToSlash(cwd)
	for _, v := range []string{raw, strings.Replace(raw, `"user"`, `"project"`, 1), strings.ReplaceAll(raw, "trusted", "untrusted"), strings.Replace(raw, "brigade_status", "other", 1), strings.ReplaceAll(raw, "footer", "other")} {
		settings = footerSettings{}
		if err := json.Unmarshal([]byte(v), &settings); err != nil {
			t.Fatal(err)
		}
		if settings.allows(home, cwd) != (v == raw) || settings.allows(home, cwd+"/other") {
			t.Fatal("wrong consent")
		}
	}
	var target footerThread
	target.ID = "test"
	target.Workspace.Cwd = cwd
	doc := fmt.Sprintf(`{"id":"test","cwd":%q,"originator":"codex-tui","threadSource":"user","canAcceptDirectInput":true,"status":{"type":"idle"},"environments":[{"environmentId":"local","cwd":%q}]}`, cwd, cwd)
	for _, word := range []string{"", "test", "codex-tui", "user", "idle", "local"} {
		var i footerIdentity
		raw := doc
		if word != "" {
			raw = strings.Replace(doc, `"`+word+`"`, `"wrong"`, 1)
		}
		if err := json.Unmarshal([]byte(raw), &i); err != nil || i.matches(target) != (word == "") {
			t.Errorf("identity %q: %v", word, err)
		}
	}
	var h footerHooks
	if err := json.Unmarshal([]byte(fmt.Sprintf(`{"data":[{"cwd":%q}]}`, cwd)), &h); err != nil {
		t.Fatal(err)
	}
	root := filepath.Join(home, "plugins", "cache", "brigade", "brigade", "1")
	for event, sub := range map[string]string{"sessionStart": "session-start", "userPromptSubmit": "prompt", "sessionEnd": "session-end"} {
		if h.root(home, cwd) != "" {
			t.Fatal("accepted incomplete hooks")
		}
		h.Data[0].Hooks = append(h.Data[0].Hooks, footerHook{Event: event, Plugin: "brigade@brigade", Source: "plugin", Path: filepath.Join(root, "hooks", "hooks.json"), Enabled: true, Trust: "trusted", Handler: "command", Command: fmt.Sprintf(`"%s/bin/brigade" hook %s --host codex --plugin-root "%s"`, root, sub, root)})
	}
	if h.root(home, cwd) != root {
		t.Fatal("expected trusted plugin")
	}
	first := &h.Data[0].Hooks[0]
	orig := *first
	for _, change := range []func(){func() { first.Enabled = false }, func() { first.Trust = "untrusted" }, func() { first.Plugin = "other" }, func() { first.Path += "x" }, func() { first.Command += " extra" }} {
		*first = orig
		change()
		if h.root(home, cwd) != "" {
			t.Fatal("accepted modified hook")
		}
	}
}
