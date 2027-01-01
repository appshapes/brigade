//go:build !windows

package syncthing

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json/v2"
	"errors"
	"maps"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/procutil"
	engine "github.com/appshapes/brigade/internal/syncthing"
	"github.com/appshapes/brigade/internal/syncthing/syncthingtest"
	"github.com/appshapes/brigade/internal/testutil"
)

// testDeps points the adapter at srv and at the fake syncthing script (run
// as /bin/sh <script>, the repository's fixture rule), with short waits.
func testDeps(srv *httptest.Server, script string) engine.Deps {
	return engine.Deps{
		Syncthing: func() ([]string, error) {
			if script == "" {
				return nil, exec.ErrNotFound
			}
			return []string{"/bin/sh", script}, nil
		},
		BaseURL:   func(int) string { return srv.URL },
		StartWait: 5 * time.Second,
		StopWait:  2 * time.Second,
	}
}

type outcome struct {
	exit   int
	stdout string
	stderr string
	env    struct {
		OK     bool           `json:"ok"`
		Result map[string]any `json:"result"`
		Error  struct {
			Code    string            `json:"code"`
			Details map[string]string `json:"details"`
		} `json:"error"`
	}
}

// invoke runs one verb in-process with req on stdin.
func invoke(t *testing.T, d engine.Deps, verb string, req any) outcome {
	t.Helper()
	return invokeEnv(t, d, []string{"PATH=/usr/bin:/bin", "HOME=" + t.TempDir()}, verb, req)
}

func invokeEnv(t *testing.T, d engine.Deps, environ []string, verb string, req any) outcome {
	t.Helper()
	raw, err := json.Marshal(req)
	if err != nil {
		t.Fatal(err)
	}
	var out, errb bytes.Buffer
	var o outcome
	o.exit = run([]string{verb}, bytes.NewReader(raw), &out, &errb, environ, d)
	o.stdout, o.stderr = out.String(), errb.String()
	if strings.Count(o.stdout, "\n") != 1 {
		t.Fatalf("%s: stdout is not exactly one envelope line: %q", verb, o.stdout)
	}
	if err := json.Unmarshal([]byte(o.stdout), &o.env); err != nil {
		t.Fatalf("%s: stdout is not an envelope: %v (%q)", verb, err, o.stdout)
	}
	if strings.Contains(o.stdout+o.stderr, syncthingtest.Key) {
		t.Errorf("%s: the API key reached stdout or stderr", verb)
	}
	return o
}

func mustOK(t *testing.T, o outcome, verb string) map[string]any {
	t.Helper()
	if o.exit != 0 || !o.env.OK {
		t.Fatalf("%s: exit %d, stdout %q, stderr %q", verb, o.exit, o.stdout, o.stderr)
	}
	return o.env.Result
}

// runningHome prepares a home whose daemon is "running": config.xml with
// the test key, a kept port, and daemon.pid naming a live sleeper (with
// its real start token). It returns the state dir and the sleeper's pid.
func runningHome(t *testing.T) (string, int) {
	t.Helper()
	stateDir := t.TempDir()
	home := filepath.Join(stateDir, "sync", "syncthing")
	if err := os.MkdirAll(filepath.Join(home, "refs"), 0o700); err != nil {
		t.Fatal(err)
	}
	writeFile(t, filepath.Join(home, "config.xml"), `<configuration version="37"><gui enabled="true"><address>127.0.0.1:1</address><apikey>`+syncthingtest.Key+`</apikey></gui></configuration>`)
	writeFile(t, filepath.Join(home, "port"), "1\n")
	pid := testutil.NewSleeper(t)
	info, err := procutil.Lookup(pid)
	if err != nil {
		t.Fatal(err)
	}
	writeFile(t, filepath.Join(home, "daemon.pid"), strconv.Itoa(pid)+" "+info.StartToken+"\n")
	return stateDir, pid
}

func writeFile(t *testing.T, path, body string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(body), 0o600); err != nil {
		t.Fatal(err)
	}
}

func TestDescribe(t *testing.T) {
	t.Parallel()
	_, srv := syncthingtest.New(t)
	res := mustOK(t, invoke(t, testDeps(srv, ""), "describe", map[string]any{}), "describe")
	if res["name"] != "syncthing" || res["protocol_version"] != "sync/1" || res["version"] == "" {
		t.Errorf("describe = %v", res)
	}
}

func TestUsageAndInputRefusals(t *testing.T) {
	t.Parallel()
	_, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	for _, args := range [][]string{nil, {"bogus"}, {"attach", "extra"}} {
		var out, errb bytes.Buffer
		if exit := run(args, strings.NewReader("{}"), &out, &errb, nil, d); exit != 2 || !strings.Contains(out.String(), `"code":"usage"`) {
			t.Errorf("%v: exit %d, stdout %q", args, exit, out.String())
		}
	}
	for _, id := range []string{"", "..", "a/b"} {
		o := invoke(t, d, "attach", map[string]any{"state_dir": t.TempDir(), "session_id": id})
		if o.exit != 3 || o.env.Error.Code != "invalid_input" {
			t.Errorf("session_id %q: exit %d, stdout %q", id, o.exit, o.stdout)
		}
	}
	o := invoke(t, d, "status", map[string]any{"state_dir": "relative/dir"})
	if o.exit != 3 {
		t.Errorf("relative state_dir: exit %d, stdout %q", o.exit, o.stdout)
	}
	// apply's optional members (card 263): a team peer needs a descriptor,
	// and a root is an absolute path.
	for name, extra := range map[string]map[string]any{
		"team_peers": {"team_peers": []map[string]string{{"peer": "", "label": "nobody"}}},
		"root":       {"root": "relative/checkout"},
	} {
		req := map[string]any{"state_dir": t.TempDir(), "session_id": "s1", "folders": []map[string]string{}, "peers": []map[string]string{}}
		maps.Copy(req, extra)
		o := invoke(t, d, "apply", req)
		if o.exit != 3 || o.env.Error.Code != "invalid_input" || o.env.Error.Details["field"] != name {
			t.Errorf("a bad %s: exit %d, stdout %q", name, o.exit, o.stdout)
		}
	}
}

func TestStatusWithNoDaemon(t *testing.T) {
	t.Parallel()
	_, srv := syncthingtest.New(t)
	res := mustOK(t, invoke(t, testDeps(srv, ""), "status", map[string]any{"state_dir": t.TempDir()}), "status")
	if res["running"] != false || res["peer"] != "" || len(res["folders"].([]any)) != 0 || len(res["peers"].([]any)) != 0 {
		t.Errorf("status = %v, want not running with empty lists", res)
	}
}

func TestApplyIntroducesPeersAndSharesFolders(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	project := t.TempDir()
	taken := filepath.Join(project, "taken")
	fake.Extra = []engine.ConfiguredFolder{{ID: "someone-else", Path: taken}}
	fake.Connected["PEERONE"] = true
	req := map[string]any{
		"state_dir":  stateDir,
		"session_id": "s1",
		"folders": []map[string]string{
			{"id": "brigade-aaaa-1111", "path": filepath.Join(project, "docs", "shared"), "label": "repo/docs/shared"},
			{"id": "brigade-aaaa-2222", "path": taken, "label": "repo/taken"},
		},
		"peers": []map[string]string{
			{"peer": "PEERONE", "label": "alice"},
			{"peer": "BADPEER", "label": "broken"},
			{"peer": "PEERTWO", "label": "bob"},
		},
	}
	for range 2 { // apply is idempotent: the second run changes nothing
		res := mustOK(t, invoke(t, d, "apply", req), "apply")
		folders := res["folders"].([]any)
		if len(folders) != 2 ||
			folders[0].(map[string]any)["state"] != "idle" ||
			folders[1].(map[string]any)["state"] != "conflict_path" {
			t.Errorf("apply folders = %v", folders)
		}
		peers := res["peers"].([]any)
		if len(peers) != 3 || peers[0].(map[string]any)["connected"] != true || peers[2].(map[string]any)["connected"] != false {
			t.Errorf("apply peers = %v", peers)
		}
	}
	if fi, err := os.Stat(filepath.Join(project, "docs", "shared")); err != nil || !fi.IsDir() {
		t.Errorf("the folder was not created: %v", err)
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	if len(fake.Devices) != 2 || fake.Devices[0].Name != "alice" || fake.Devices[0].Addresses[0] != "dynamic" {
		t.Errorf("devices = %+v", fake.Devices)
	}
	if len(fake.Folders) != 1 {
		t.Fatalf("folders = %+v, want only the unconflicted one", fake.Folders)
	}
	f := fake.Folders[0]
	want := []engine.DeviceRef{{DeviceID: "PEERONE"}, {DeviceID: "PEERTWO"}}
	if f.ID != "brigade-aaaa-1111" || f.Label != "repo/docs/shared" || f.Type != "sendreceive" ||
		!slices.Equal(f.Devices, want) || f.Versioning.Type != "trashcan" || f.Versioning.Params["cleanoutDays"] != "14" ||
		!f.FSWatcherEnabled || f.RescanIntervalS != 60 {
		t.Errorf("folder object = %+v", f)
	}
	if fake.BadKey != 0 {
		t.Errorf("%d calls carried the wrong API key", fake.BadKey)
	}
}

// TestApplyKeepsWhatItDidNotAdd: a device a person added to the instance
// by hand — an always-on server sharing the same folder id — stays in the
// instance exactly as it was added, and stays in the folder's device list
// (with Syncthing's own members of its entry), round after round; a
// roster peer the instance already knows is not re-posted.
func TestApplyKeepsWhatItDidNotAdd(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	path := filepath.Join(t.TempDir(), "shared")
	server := engine.DeviceConfig{DeviceID: "SERVER", Name: "the server", Addresses: []string{"tcp://server.example:22000"}}
	fake.Devices = []engine.DeviceConfig{server, {DeviceID: "PEERTWO", Name: "bob by hand", Addresses: []string{"tcp://bob.example:22000"}}}
	fake.Folders = []engine.FolderConfig{{
		ID: "brigade-aaaa-1111", Path: path,
		Devices: []engine.DeviceRef{{DeviceID: syncthingtest.ID}, {DeviceID: "SERVER", EncryptionPassword: "server-folder-password"}},
	}}
	req := map[string]any{
		"state_dir": stateDir,
		"folders":   []map[string]string{{"id": "brigade-aaaa-1111", "path": path, "label": "repo/shared"}},
		"peers":     []map[string]string{{"peer": "PEERONE", "label": "alice"}, {"peer": "PEERTWO", "label": "bob"}},
	}
	for round := range 2 {
		res := mustOK(t, invoke(t, d, "apply", req), "apply")
		if fs := res["folders"].([]any); len(fs) != 1 || fs[0].(map[string]any)["state"] != "idle" {
			t.Fatalf("round %d: apply folders = %v", round, fs)
		}
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	want := []engine.DeviceRef{{DeviceID: syncthingtest.ID}, {DeviceID: "SERVER", EncryptionPassword: "server-folder-password"}, {DeviceID: "PEERONE"}, {DeviceID: "PEERTWO"}}
	if len(fake.Folders) != 1 || !slices.Equal(fake.Folders[0].Devices, want) {
		t.Fatalf("folder devices = %+v, want %+v (the hand-added server kept, the peers added)", fake.Folders, want)
	}
	if fake.DevicePosts != 1 {
		t.Errorf("%d device posts, want 1: only PEERONE was unknown, and only in the first round", fake.DevicePosts)
	}
	byID := map[string]engine.DeviceConfig{}
	for _, dc := range fake.Devices {
		byID[dc.DeviceID] = dc
	}
	if got := byID["SERVER"]; got.Name != server.Name || !slices.Equal(got.Addresses, server.Addresses) {
		t.Errorf("the hand-added server device changed: %+v", got)
	}
	if got := byID["PEERTWO"]; got.Name != "bob by hand" || got.Addresses[0] != "tcp://bob.example:22000" {
		t.Errorf("a device the instance already knew was re-posted: %+v", got)
	}
	if got := byID["PEERONE"]; got.Name != "alice" || !slices.Equal(got.Addresses, []string{"dynamic"}) {
		t.Errorf("the new peer = %+v", got)
	}
}

// TestApplyLeavesAFolderHeldAtAnotherPath: the folder id is already held
// at another path — the same folder of a second clone of the repository
// on this machine — so this checkout's apply reports conflict_path and
// leaves it exactly where it is, round after round, and creates nothing.
// The same path spelled through a symlink is not a conflict.
func TestApplyLeavesAFolderHeldAtAnotherPath(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	first := filepath.Join(t.TempDir(), "clone-1", "shared")
	second := filepath.Join(t.TempDir(), "clone-2", "shared")
	fake.Folders = []engine.FolderConfig{{ID: "brigade-aaaa-1111", Path: first, Devices: []engine.DeviceRef{{DeviceID: syncthingtest.ID}}}}
	req := map[string]any{
		"state_dir": stateDir,
		"folders":   []map[string]string{{"id": "brigade-aaaa-1111", "path": second, "label": "repo/shared"}},
		"peers":     []map[string]string{{"peer": "PEERONE", "label": "alice"}},
	}
	for range 2 {
		res := mustOK(t, invoke(t, d, "apply", req), "apply")
		if fs := res["folders"].([]any); len(fs) != 1 || fs[0].(map[string]any)["state"] != "conflict_path" {
			t.Fatalf("apply folders = %v, want conflict_path", fs)
		}
	}
	fake.Mu.Lock()
	if fake.FolderPosts != 0 || fake.Folders[0].Path != first {
		t.Errorf("the held folder was re-posted (%d posts) or moved to %s", fake.FolderPosts, fake.Folders[0].Path)
	}
	fake.Mu.Unlock()
	if _, err := os.Stat(second); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("the conflicting checkout's folder was created: %v", err)
	}

	// The held path, reached through a symlink, is the same folder.
	if err := os.MkdirAll(first, 0o700); err != nil {
		t.Fatal(err)
	}
	link := filepath.Join(t.TempDir(), "link")
	if err := os.Symlink(filepath.Dir(first), link); err != nil {
		t.Fatal(err)
	}
	req["folders"] = []map[string]string{{"id": "brigade-aaaa-1111", "path": filepath.Join(link, "shared"), "label": "repo/shared"}}
	res := mustOK(t, invoke(t, d, "apply", req), "apply")
	if fs := res["folders"].([]any); fs[0].(map[string]any)["state"] != "idle" {
		t.Errorf("the same path through a symlink: folders = %v, want idle", fs)
	}
}

// testFolderID is foldersync.FolderID, the id every checkout of the
// repository derives (docs/sync-adapters.md, "Folder ids"): the hash is
// of "<repository>/<folder>", the folder's label.
func testFolderID(ref, repository, folder string) string {
	return testLegacyID(ref, repository+"/"+folder)
}

// testLegacyID is foldersync.LegacyFolderID, the id of 0.11.0 to 0.15.0:
// the hash is of the folder alone.
func testLegacyID(ref, folder string) string {
	sum := sha256.Sum256([]byte(folder))
	return "brigade-" + ref + "-" + hex.EncodeToString(sum[:])[:12]
}

// TestApplyPausesAFolderTheProjectNoLongerLists: a folder this checkout
// shared and its project then drops is paused — PATCHed once, reported
// `paused` every round, its configuration and its directory kept — ".."
// folders included; listing it again un-pauses it through the ordinary
// post. It runs for both derivations of the id: the one since 0.16.0 and
// the earlier one, whose folders an instance may still hold. Another
// repository's folder of the same team, a folder under this team's prefix
// whose label proves no name, and another team's folder stay as they are.
func TestApplyPausesAFolderTheProjectNoLongerLists(t *testing.T) {
	t.Parallel()
	for name, id := range map[string]func(ref, repository, folder string) string{
		"ids since 0.16.0":        testFolderID,
		"ids of 0.11.0 to 0.15.0": func(ref, _, folder string) string { return testLegacyID(ref, folder) },
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			testApplyPauses(t, id)
		})
	}
}

func testApplyPauses(t *testing.T, id func(ref, repository, folder string) string) {
	t.Helper()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	work := t.TempDir()
	root := filepath.Join(work, "repo")
	folder := func(name string) map[string]string {
		return map[string]string{"id": id("6f0f2b41", "repo", name), "path": filepath.Join(root, name), "label": "repo/" + name}
	}
	untouched := []engine.FolderConfig{
		// Another repository of the same team, beside this one.
		{ID: id("6f0f2b41", "other", "notes"), Label: "other/notes", Path: filepath.Join(work, "other", "notes")},
		// Under this team's prefix, but its label proves no folder name.
		{ID: id("6f0f2b41", "repo", "kept"), Label: "the server's copy", Path: filepath.Join(root, "kept")},
		// Another team's folder at a path this checkout would use.
		{ID: id("0a0b0c0d", "repo", "gone"), Label: "repo/gone", Path: filepath.Join(root, "gone")},
	}
	fake.Folders = slices.Clone(untouched)
	all := []map[string]string{folder("docs"), folder("shared/deep"), folder("../beside")}
	req := map[string]any{"state_dir": stateDir, "folders": all, "peers": []map[string]string{}}
	states := func(res map[string]any) map[string]string {
		out := map[string]string{}
		for _, f := range res["folders"].([]any) {
			m := f.(map[string]any)
			out[m["id"].(string)] = m["state"].(string)
		}
		return out
	}
	mustOK(t, invoke(t, d, "apply", req), "apply")

	req["folders"] = []map[string]string{folder("docs")}
	for round := range 2 {
		got := states(mustOK(t, invoke(t, d, "apply", req), "apply"))
		want := map[string]string{all[0]["id"]: "idle", all[1]["id"]: "paused", all[2]["id"]: "paused"}
		if !maps.Equal(got, want) {
			t.Fatalf("round %d: apply folders = %v, want %v", round, got, want)
		}
	}
	fake.Mu.Lock()
	if fake.Pauses != 2 {
		t.Errorf("%d pauses, want 2: each dropped folder is paused once", fake.Pauses)
	}
	for _, c := range fake.Folders {
		if slices.ContainsFunc(untouched, func(u engine.FolderConfig) bool { return u.ID == c.ID }) && c.Paused {
			t.Errorf("folder %s (%s) is not this checkout's and was paused", c.ID, c.Label)
		}
	}
	if len(fake.Folders) != len(untouched)+3 || len(fake.Deletes) != 0 {
		t.Errorf("folders = %+v, deletes %v: a dropped folder's configuration was removed", fake.Folders, fake.Deletes)
	}
	fake.Mu.Unlock()
	for _, p := range []string{filepath.Join(root, "shared", "deep"), filepath.Join(work, "beside")} {
		if fi, err := os.Stat(p); err != nil || !fi.IsDir() {
			t.Errorf("a paused folder's directory is gone: %v", err)
		}
	}

	req["folders"] = all
	got := states(mustOK(t, invoke(t, d, "apply", req), "apply"))
	for _, f := range all {
		if got[f["id"]] != "idle" {
			t.Errorf("listed again: %s = %q, want idle", f["label"], got[f["id"]])
		}
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	for _, c := range fake.Folders {
		if c.Paused {
			t.Errorf("folder %s is still paused after the project listed it again", c.Label)
		}
	}
}

// TestApplySharesATeamFolderWithTheTeamsPeers: a folder the request marks
// `team` — the board (card 263) — is shared with `team_peers`, the peers
// of the whole team's sessions, and every other folder with `peers`, the
// repository's; a peer in both lists is added once and reported once.
// The team folder is not a checkout's: an apply that does not name it
// — another session's, or an older version's — leaves it as it is, and
// an apply that names it alone pauses nothing of a checkout's.
func TestApplySharesATeamFolderWithTheTeamsPeers(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	root := filepath.Join(t.TempDir(), "repo")
	const ref = "6f0f2b41"
	docs := map[string]any{"id": testFolderID(ref, "repo", "docs"), "path": filepath.Join(root, "docs"), "label": "repo/docs"}
	// foldersync.BoardFolder: the id hashes "/board", the label is fixed.
	board := map[string]any{"id": testLegacyID(ref, "/board"), "path": filepath.Join(stateDir, "boards", "team-key"), "label": "team board", "team": true}
	fake.Connected["PEERTWO"] = true
	req := map[string]any{
		"state_dir": stateDir, "session_id": "s1",
		"folders": []map[string]any{docs, board},
		"peers":   []map[string]string{{"peer": "PEERONE", "label": "alice"}},
		"team_peers": []map[string]string{
			{"peer": "PEERONE", "label": "alice"},
			{"peer": "PEERTWO", "label": "bob"},
			{"peer": "BADPEER", "label": "broken"},
		},
	}
	for range 2 { // idempotent
		res := mustOK(t, invoke(t, d, "apply", req), "apply")
		folders := res["folders"].([]any)
		if len(folders) != 2 || folders[0].(map[string]any)["state"] != "idle" || folders[1].(map[string]any)["state"] != "idle" {
			t.Fatalf("apply folders = %v", folders)
		}
		var peers []string
		for _, p := range res["peers"].([]any) {
			m := p.(map[string]any)
			peers = append(peers, m["peer"].(string)+"="+strconv.FormatBool(m["connected"].(bool)))
		}
		if want := []string{"PEERONE=false", "PEERTWO=true", "BADPEER=false"}; !slices.Equal(peers, want) {
			t.Fatalf("apply peers = %v, want %v", peers, want)
		}
	}
	devicesOf := func(id string) []string {
		fake.Mu.Lock()
		defer fake.Mu.Unlock()
		for _, c := range fake.Folders {
			if c.ID == id {
				var out []string
				for _, dev := range c.Devices {
					out = append(out, dev.DeviceID)
				}
				return out
			}
		}
		return nil
	}
	if got := devicesOf(docs["id"].(string)); !slices.Equal(got, []string{"PEERONE"}) {
		t.Errorf("the project folder's devices = %v, want the repository's peer alone", got)
	}
	if got := devicesOf(board["id"].(string)); !slices.Equal(got, []string{"PEERONE", "PEERTWO"}) {
		t.Errorf("the team folder's devices = %v, want every teammate's usable peer", got)
	}
	fake.Mu.Lock()
	if len(fake.Devices) != 2 {
		t.Errorf("devices = %+v, want each peer added once", fake.Devices)
	}
	fake.Mu.Unlock()

	// An apply without the team folder, then one with it alone.
	for _, folders := range [][]map[string]any{{docs}, {board}} {
		req["folders"] = folders
		res := mustOK(t, invoke(t, d, "apply", req), "apply")
		if got := res["folders"].([]any); len(got) != 1 || got[0].(map[string]any)["state"] != "idle" {
			t.Fatalf("apply of %v: folders = %v", folders[0]["label"], got)
		}
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	if fake.Pauses != 0 || len(fake.Deletes) != 0 || len(fake.Folders) != 2 {
		t.Errorf("pauses %d, deletes %v, folders %+v: an apply touched a folder it did not name", fake.Pauses, fake.Deletes, fake.Folders)
	}
}

// TestApplyPausesAFolderOfAProjectThatKeepsOnlyItsBoard: a project that
// stops listing folders and keeps its team's board requests the board
// alone, whose label proves no folder name. The request's `root` — the
// checkout's toplevel, sent with a team folder — is what still tells
// apply which folder this checkout dropped: it is paused, as a dropped
// folder is in a project that lists another. Another checkout's folder
// stays as it is; and with no `root` nothing is paused.
func TestApplyPausesAFolderOfAProjectThatKeepsOnlyItsBoard(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	work := t.TempDir()
	root := filepath.Join(work, "repo")
	const ref = "6f0f2b41"
	docs := map[string]any{"id": testFolderID(ref, "repo", "docs"), "path": filepath.Join(root, "docs"), "label": "repo/docs"}
	board := map[string]any{"id": testLegacyID(ref, "/board"), "path": filepath.Join(stateDir, "boards", "team"), "label": "team board", "team": true}
	// The same team's other repository, on this machine too.
	other := engine.FolderConfig{ID: testFolderID(ref, "other", "docs"), Label: "other/docs", Path: filepath.Join(work, "other", "docs")}
	fake.Folders = []engine.FolderConfig{other}
	req := map[string]any{
		"state_dir": stateDir, "session_id": "s1", "root": root,
		"folders": []map[string]any{docs, board}, "peers": []map[string]string{}, "team_peers": []map[string]string{},
	}
	mustOK(t, invoke(t, d, "apply", req), "apply")

	states := func(res map[string]any) map[string]string {
		out := map[string]string{}
		for _, f := range res["folders"].([]any) {
			m := f.(map[string]any)
			out[m["id"].(string)] = m["state"].(string)
		}
		return out
	}
	// The project drops `docs` and keeps the board. Without the root,
	// nothing anchors the dropped folder.
	req["folders"] = []map[string]any{board}
	delete(req, "root")
	if got := states(mustOK(t, invoke(t, d, "apply", req), "apply")); len(got) != 1 || got[board["id"].(string)] != "idle" {
		t.Fatalf("apply with no root: folders = %v", got)
	}
	fake.Mu.Lock()
	if fake.Pauses != 0 {
		t.Errorf("%d pauses with no root", fake.Pauses)
	}
	fake.Mu.Unlock()

	req["root"] = root
	for round := range 2 {
		got := states(mustOK(t, invoke(t, d, "apply", req), "apply"))
		want := map[string]string{board["id"].(string): "idle", docs["id"].(string): "paused"}
		if !maps.Equal(got, want) {
			t.Fatalf("round %d: apply folders = %v, want %v", round, got, want)
		}
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	if fake.Pauses != 1 {
		t.Errorf("%d pauses, want 1: the dropped folder is paused once", fake.Pauses)
	}
	for _, c := range fake.Folders {
		if (c.ID == other.ID || c.ID == board["id"]) && c.Paused {
			t.Errorf("folder %s (%s) was paused", c.ID, c.Label)
		}
	}
}

// TestFolderNameIsProvenByTheID pins how a label gives up its folder name
// (formerFolders stands on it): since 0.16.0 the id hashes the whole
// label and the name follows its first "/"; before, the id hashed the name
// alone, which may be the whole label or follow any "/" of it.
func TestFolderNameIsProvenByTheID(t *testing.T) {
	t.Parallel()
	const prefix = "brigade-6f0f2b41-"
	for _, tc := range []struct {
		about, id, label, want string
	}{
		{"since 0.16.0", testFolderID("6f0f2b41", "repo", "docs"), "repo/docs", "docs"},
		{"since 0.16.0, nested", testFolderID("6f0f2b41", "repo", "docs/shared"), "repo/docs/shared", "docs/shared"},
		{"since 0.16.0, above the checkout", testFolderID("6f0f2b41", "repo", "../notes"), "repo/../notes", "../notes"},
		{"since 0.16.0, a name with a space", testFolderID("6f0f2b41", "my repo", "docs"), "my repo/docs", "docs"},
		{"before, labelled", testLegacyID("6f0f2b41", "docs"), "repo/docs", "docs"},
		{"before, nested", testLegacyID("6f0f2b41", "docs/shared"), "repo/docs/shared", "docs/shared"},
		{"before, a label of the member's own", testLegacyID("6f0f2b41", "docs"), "my desk/docs", "docs"},
		{"before, no label shared", testLegacyID("6f0f2b41", "docs"), "docs", "docs"},
		{"another repository's label", testFolderID("6f0f2b41", "repo", "docs"), "other/docs", ""},
		{"a label edited by hand", testFolderID("6f0f2b41", "repo", "docs"), "the server's copy", ""},
		{"no repository before the folder", testLegacyID("6f0f2b41", "/docs"), "/docs", ""},
		{"a name that is not clean", testLegacyID("6f0f2b41", "repo/docs/"), "repo/docs/", ""},
	} {
		got, ok := folderName(prefix, tc.id, tc.label)
		if got != tc.want || ok != (tc.want != "") {
			t.Errorf("%s: folderName(%q) = (%q, %v), want %q", tc.about, tc.label, got, ok, tc.want)
		}
	}
}

// TestApplyMovesAFolderToItsNewID is the upgrade of card 42: the instance
// holds this checkout's folder under the id it had before 0.16.0, and the
// request names that id as `replaces`. The earlier folder's configuration
// is removed and the folder posted under its new id, at the same path,
// with every device the earlier one had — a server a person added by
// hand among them — plus the peers. The same earlier id at ANOTHER path
// is another checkout's and stays. The second round changes nothing, and
// the moved folder is never taken for one the project dropped.
func TestApplyMovesAFolderToItsNewID(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	work := t.TempDir()
	path := filepath.Join(work, "web", ".brigade")
	elsewhere := filepath.Join(work, "web-second-clone", ".brigade")
	if err := os.MkdirAll(path, 0o750); err != nil { //nolint:gosec // G301: a project folder
		t.Fatal(err)
	}
	writeFile(t, filepath.Join(path, "kept.md"), "a file the folder already holds\n")
	legacy, scoped := testLegacyID("6f0f2b41", ".brigade"), testFolderID("6f0f2b41", "web", ".brigade")
	otherLegacy := testLegacyID("6f0f2b41", "docs")
	server := engine.DeviceRef{DeviceID: "SERVER", EncryptionPassword: "server-folder-password"}
	fake.Devices = []engine.DeviceConfig{{DeviceID: "SERVER", Name: "the server", Addresses: []string{"tcp://server.example:22000"}}}
	fake.Folders = []engine.FolderConfig{
		{ID: legacy, Label: "web/.brigade", Path: path, Devices: []engine.DeviceRef{{DeviceID: syncthingtest.ID}, server, {DeviceID: "PEERONE"}}},
		// The earlier id of another folder, held by a second clone.
		{ID: otherLegacy, Label: "web/docs", Path: filepath.Join(work, "web-second-clone", "docs")},
	}
	req := map[string]any{
		"state_dir": stateDir,
		"folders": []map[string]string{
			{"id": scoped, "replaces": legacy, "path": path, "label": "web/.brigade"},
			{"id": testFolderID("6f0f2b41", "web", "docs"), "replaces": otherLegacy, "path": filepath.Join(work, "web", "docs"), "label": "web/docs"},
		},
		"peers": []map[string]string{{"peer": "PEERONE", "label": "alice"}, {"peer": "PEERTWO", "label": "bob"}},
	}
	for round := range 2 {
		res := mustOK(t, invoke(t, d, "apply", req), "apply")
		fs := res["folders"].([]any)
		if len(fs) != 2 || fs[0].(map[string]any)["id"] != scoped || fs[0].(map[string]any)["state"] != "idle" || fs[1].(map[string]any)["state"] != "idle" {
			t.Fatalf("round %d: apply folders = %v, want the two folders idle under their new ids and nothing paused", round, fs)
		}
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	if !slices.Equal(fake.Deletes, []string{legacy}) {
		t.Fatalf("deletes = %v, want the earlier id at this path, once", fake.Deletes)
	}
	byID := map[string]engine.FolderConfig{}
	for _, c := range fake.Folders {
		byID[c.ID] = c
	}
	if _, still := byID[legacy]; still {
		t.Error("the earlier id is still configured")
	}
	moved := byID[scoped]
	want := []engine.DeviceRef{{DeviceID: syncthingtest.ID}, server, {DeviceID: "PEERONE"}, {DeviceID: "PEERTWO"}}
	if moved.Path != path || moved.Label != "web/.brigade" || moved.Paused || !slices.Equal(moved.Devices, want) {
		t.Errorf("the moved folder = %+v, want it at %s with devices %+v", moved, path, want)
	}
	if kept := byID[otherLegacy]; kept.Path != filepath.Join(work, "web-second-clone", "docs") || kept.Paused {
		t.Errorf("the earlier id held at another path = %+v, want it as it was", kept)
	}
	if fake.Pauses != 0 {
		t.Errorf("%d pauses: a moved folder is not a dropped one", fake.Pauses)
	}
	if got := readFile(t, filepath.Join(path, "kept.md")); got != "a file the folder already holds\n" {
		t.Errorf("the folder's file = %q", got)
	}
	if _, err := os.Stat(elsewhere); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("another checkout's folder was created: %v", err)
	}
}

// TestApplyMovesNothingItCannotPlace: the earlier folder stays configured
// whenever removing it would not let the new id take the path — the new
// id is held by a second clone, a third id holds the path, or Syncthing
// refuses the removal — and the folder is reported conflict_path, to be
// tried again next round. A request that names an earlier id the instance
// does not hold is an ordinary first share.
func TestApplyMovesNothingItCannotPlace(t *testing.T) {
	t.Parallel()
	legacy, scoped := testLegacyID("6f0f2b41", "docs"), testFolderID("6f0f2b41", "repo", "docs")
	for name, tc := range map[string]struct {
		held       func(path, elsewhere string) []engine.FolderConfig
		failDelete bool
		state      string
		posts      int
	}{
		"the new id is a second clone's": {
			held: func(path, elsewhere string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: legacy, Label: "repo/docs", Path: path}, {ID: scoped, Label: "repo/docs", Path: elsewhere}}
			},
			state: "conflict_path",
		},
		"a third id holds the path": {
			held: func(path, _ string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: legacy, Label: "repo/docs", Path: path}, {ID: "by-hand", Label: "mine", Path: path}}
			},
			state: "conflict_path",
		},
		"the removal is refused": {
			held: func(path, _ string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: legacy, Label: "repo/docs", Path: path}}
			},
			failDelete: true, state: "conflict_path",
		},
		"the earlier id is another checkout's": {
			held: func(_, elsewhere string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: legacy, Label: "other/docs", Path: elsewhere}}
			},
			state: "idle", posts: 1,
		},
		"no earlier folder": {
			held:  func(_, _ string) []engine.FolderConfig { return nil },
			state: "idle", posts: 1,
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			fake, srv := syncthingtest.New(t)
			d := testDeps(srv, "")
			stateDir, _ := runningHome(t)
			work := t.TempDir()
			path, elsewhere := filepath.Join(work, "repo", "docs"), filepath.Join(work, "clone-2", "docs")
			before := tc.held(path, elsewhere)
			fake.Folders = slices.Clone(before)
			fake.FailDelete = tc.failDelete
			req := map[string]any{
				"state_dir": stateDir,
				"folders":   []map[string]string{{"id": scoped, "replaces": legacy, "path": path, "label": "repo/docs"}},
				"peers":     []map[string]string{},
			}
			res := mustOK(t, invoke(t, d, "apply", req), "apply")
			if fs := res["folders"].([]any); len(fs) != 1 || fs[0].(map[string]any)["state"] != tc.state {
				t.Fatalf("apply folders = %v, want %s", fs, tc.state)
			}
			fake.Mu.Lock()
			defer fake.Mu.Unlock()
			if len(fake.Deletes) != 0 || fake.Pauses != 0 || fake.FolderPosts != tc.posts {
				t.Errorf("deletes %v, pauses %d, posts %d; want none, none and %d", fake.Deletes, fake.Pauses, fake.FolderPosts, tc.posts)
			}
			for _, b := range before {
				if !slices.ContainsFunc(fake.Folders, func(c engine.FolderConfig) bool { return c.ID == b.ID && c.Path == b.Path && !c.Paused }) {
					t.Errorf("folder %s at %s did not stay as it was: %+v", b.ID, b.Path, fake.Folders)
				}
			}
		})
	}
}

// hangCatcher bounds a wait for a process outside the test: a daemon that
// is gone once killed, a real Syncthing that has written a folder's
// marker. It catches a hang and holds no speed: how soon such a process
// acts depends on the machine's load (work item 448).
const hangCatcher = 30 * time.Second

// The two teams of the tests of work item 275: the team a checkout's team
// file named before, and the one it names now.
const (
	earlierTeamRef = "0a465da2"
	thisTeamRef    = "3b8904c6"
)

// writeTeamFile writes the team file of the checkout at root, naming the
// team whose reference begins ref8: a UUID, hyphens and all, as a real
// reference is.
func writeTeamFile(t *testing.T, root, ref8 string) {
	t.Helper()
	writeTeamFileNaming(t, root, ref8+"-0f0f-4f0f-8f0f-0f0f0f0f0f0f")
}

// writeTeamFileNaming writes the team file of the checkout at root with
// teamRef as its `team_ref`, whatever its shape.
func writeTeamFileNaming(t *testing.T, root, teamRef string) {
	t.Helper()
	if err := os.MkdirAll(root, 0o750); err != nil { //nolint:gosec // G301: a checkout
		t.Fatal(err)
	}
	writeFile(t, filepath.Join(root, ".brigade.json"), `{"version":1,"adapter":"rest","team_ref":"`+teamRef+`","team_name":"ops"}`+"\n")
}

// TestApplyMovesAFolderToTheTeamItsCheckoutIsOn (work item 275): a
// repository whose team file is pointed at another team has every listed
// folder under a new id at the path it always had, and the instance still
// holds the folder there under the earlier team's id. The checkout's team
// file names the team that asks, so the earlier entry is removed, once,
// and the folder is posted under this team's id with this team's peers
// alone: none of the earlier team's devices, the files where they were,
// nothing paused. The request is the harness's: a scoped folder names its
// id of before 0.16.0 as `replaces`, and the team's board comes with it.
// The earlier team's board, at its own path, is left as it is. The same
// for a session that shares no repository name, whose ids hash the folder
// alone.
func TestApplyMovesAFolderToTheTeamItsCheckoutIsOn(t *testing.T) {
	t.Parallel()
	for name, tc := range map[string]struct {
		earlier, now, replaces, label string
		// teamRef is the team file's `team_ref` when it is not a UUID
		// that begins thisTeamRef, and heldAt how the instance has the
		// earlier entry's path written when not clean.
		teamRef string
		heldAt  func(root string) string
	}{
		"a repository's folder": {
			earlier:  testFolderID(earlierTeamRef, "brigade", ".brigade"),
			now:      testFolderID(thisTeamRef, "brigade", ".brigade"),
			replaces: testLegacyID(thisTeamRef, ".brigade"),
			label:    "brigade/.brigade",
		},
		"a team whose reference has its hyphens elsewhere": {
			earlier:  testFolderID(earlierTeamRef, "brigade", ".brigade"),
			now:      testFolderID(thisTeamRef, "brigade", ".brigade"),
			replaces: testLegacyID(thisTeamRef, ".brigade"),
			label:    "brigade/.brigade",
			teamRef:  thisTeamRef[:3] + "-" + thisTeamRef[3:6] + "-" + thisTeamRef[6:] + "ffff-team",
		},
		"an entry whose path the instance has written another way": {
			earlier:  testFolderID(earlierTeamRef, "brigade", ".brigade"),
			now:      testFolderID(thisTeamRef, "brigade", ".brigade"),
			replaces: testLegacyID(thisTeamRef, ".brigade"),
			label:    "brigade/.brigade",
			heldAt: func(root string) string {
				return root + string(filepath.Separator) + "." + string(filepath.Separator) + ".brigade" + string(filepath.Separator)
			},
		},
		"a nested folder": {
			earlier:  testFolderID(earlierTeamRef, "brigade", "docs/shared"),
			now:      testFolderID(thisTeamRef, "brigade", "docs/shared"),
			replaces: testLegacyID(thisTeamRef, "docs/shared"),
			label:    "brigade/docs/shared",
		},
		"a folder the earlier team shared before 0.16.0": {
			earlier:  testLegacyID(earlierTeamRef, ".brigade"),
			now:      testFolderID(thisTeamRef, "brigade", ".brigade"),
			replaces: testLegacyID(thisTeamRef, ".brigade"),
			label:    "brigade/.brigade",
		},
		"a folder shared with no repository name": {
			earlier: testLegacyID(earlierTeamRef, ".brigade"),
			now:     testLegacyID(thisTeamRef, ".brigade"),
			label:   ".brigade",
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			fake, srv := syncthingtest.New(t)
			d := testDeps(srv, "")
			stateDir, _ := runningHome(t)
			work := t.TempDir()
			root := filepath.Join(work, "brigade")
			_, folder, _ := strings.Cut(tc.label, "/")
			if folder == "" {
				folder = tc.label
			}
			path := filepath.Join(root, filepath.FromSlash(folder))
			earlierBoardPath, boardPath := filepath.Join(work, "state", "boards", "earlier"), filepath.Join(work, "state", "boards", "now")
			if tc.teamRef == "" {
				writeTeamFile(t, root, thisTeamRef)
			} else {
				writeTeamFileNaming(t, root, tc.teamRef)
			}
			if err := os.MkdirAll(path, 0o750); err != nil { //nolint:gosec // G301: a project folder
				t.Fatal(err)
			}
			writeFile(t, filepath.Join(path, "kept.md"), "a file the folder already holds\n")
			heldAt := path
			if tc.heldAt != nil {
				heldAt = tc.heldAt(root)
			}
			earlierBoard, board := testLegacyID(earlierTeamRef, "/board"), testLegacyID(thisTeamRef, "/board")
			fake.Devices = []engine.DeviceConfig{{DeviceID: "SERVER", Name: "the earlier team's server"}, {DeviceID: "EARLIERPEER", Name: "carol"}}
			fake.Folders = []engine.FolderConfig{
				{ID: tc.earlier, Label: tc.label, Path: heldAt, Devices: []engine.DeviceRef{{DeviceID: syncthingtest.ID}, {DeviceID: "SERVER"}, {DeviceID: "EARLIERPEER"}}},
				{ID: earlierBoard, Label: "team board", Path: earlierBoardPath, Devices: []engine.DeviceRef{{DeviceID: "EARLIERPEER"}}},
			}
			listed := map[string]any{"id": tc.now, "path": path, "label": tc.label}
			if tc.replaces != "" {
				listed["replaces"] = tc.replaces
			}
			req := map[string]any{
				"state_dir":  stateDir,
				"session_id": "now",
				"folders":    []map[string]any{listed, {"id": board, "path": boardPath, "label": "team board", "team": true}},
				"peers":      []map[string]string{{"peer": "NEWPEER", "label": "bob"}},
				"team_peers": []map[string]string{{"peer": "NEWPEER", "label": "bob"}, {"peer": "TEAMPEER", "label": "dana"}},
				"root":       root,
			}
			for round := range 2 {
				res := mustOK(t, invoke(t, d, "apply", req), "apply")
				fs := res["folders"].([]any)
				if len(fs) != 2 || fs[0].(map[string]any)["id"] != tc.now || fs[0].(map[string]any)["state"] != "idle" ||
					fs[1].(map[string]any)["id"] != board || fs[1].(map[string]any)["state"] != "idle" {
					t.Fatalf("round %d: apply folders = %v, want the folder and the board idle under this team's ids and nothing else", round, fs)
				}
			}
			fake.Mu.Lock()
			defer fake.Mu.Unlock()
			if !slices.Equal(fake.Deletes, []string{tc.earlier}) || fake.DeleteTries != 1 {
				t.Fatalf("deletes = %v in %d tries, want the earlier team's entry at this path, once", fake.Deletes, fake.DeleteTries)
			}
			byID := map[string]engine.FolderConfig{}
			for _, c := range fake.Folders {
				byID[c.ID] = c
			}
			moved := byID[tc.now]
			if moved.Path != path || moved.Label != tc.label || moved.Paused || !slices.Equal(moved.Devices, []engine.DeviceRef{{DeviceID: "NEWPEER"}}) {
				t.Errorf("the moved folder = %+v, want it at %s with this team's peer alone", moved, path)
			}
			if b := byID[board]; b.Path != boardPath || !slices.Equal(b.Devices, []engine.DeviceRef{{DeviceID: "NEWPEER"}, {DeviceID: "TEAMPEER"}}) {
				t.Errorf("this team's board = %+v, want it at %s with the team's peers", b, boardPath)
			}
			if b := byID[earlierBoard]; b.Path != earlierBoardPath || b.Paused || len(b.Devices) != 1 {
				t.Errorf("the earlier team's board = %+v, want it as it was", b)
			}
			if fake.Pauses != 0 {
				t.Errorf("%d pauses: a moved folder is not a dropped one", fake.Pauses)
			}
			if got := readFile(t, filepath.Join(path, "kept.md")); got != "a file the folder already holds\n" {
				t.Errorf("the folder's file = %q", got)
			}
		})
	}
}

// TestApplyMovesAFolderOnlyToTheTeamItsTeamFileNames (work item 275): a
// session that started while the checkout's team file named the earlier
// team still asks for the folder under that team's id. The team file
// names the other team now, so that session's apply takes nothing over:
// before the folder moved it keeps what it has, as it always did, and
// once the session of the team the checkout is on has moved the folder it
// is told `conflict_path`, round after round, and changes nothing. One
// move in all, whatever order the two apply in, for as long as the file
// says what it says.
func TestApplyMovesAFolderOnlyToTheTeamItsTeamFileNames(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	root := filepath.Join(t.TempDir(), "brigade")
	path := filepath.Join(root, ".brigade")
	writeTeamFile(t, root, thisTeamRef)
	earlier, now := testFolderID(earlierTeamRef, "brigade", ".brigade"), testFolderID(thisTeamRef, "brigade", ".brigade")
	fake.Devices = []engine.DeviceConfig{{DeviceID: "EARLIERPEER"}}
	fake.Folders = []engine.FolderConfig{{ID: earlier, Label: "brigade/.brigade", Path: path, Devices: []engine.DeviceRef{{DeviceID: "EARLIERPEER"}}}}
	apply := func(session, folder, legacyRef, peer string) string {
		t.Helper()
		res := mustOK(t, invoke(t, d, "apply", map[string]any{
			"state_dir": stateDir, "session_id": session,
			"folders": []map[string]string{{"id": folder, "replaces": testLegacyID(legacyRef, ".brigade"), "path": path, "label": "brigade/.brigade"}},
			"peers":   []map[string]string{{"peer": peer, "label": peer}},
		}), "apply")
		fs := res["folders"].([]any)
		if len(fs) != 1 || fs[0].(map[string]any)["id"] != folder {
			t.Fatalf("apply folders = %v, want %s alone", fs, folder)
		}
		return fs[0].(map[string]any)["state"].(string)
	}
	left := func() string { return apply("left-over", earlier, earlierTeamRef, "EARLIERPEER") }
	current := func() string { return apply("current", now, thisTeamRef, "NEWPEER") }

	// Before any session of the checkout's team has run: the left-over
	// session's folder is its own id at its own path, as before.
	for round := range 2 {
		if state := left(); state != "idle" {
			t.Fatalf("round %d: the left-over session before the move: %s, want its folder idle", round, state)
		}
	}
	fake.Mu.Lock()
	tries := fake.DeleteTries
	fake.Mu.Unlock()
	if tries != 0 {
		t.Fatalf("%d deletes before a session of the checkout's team ran", tries)
	}
	// The session of the team the checkout is on moves the folder.
	if state := current(); state != "idle" {
		t.Fatalf("the session of the checkout's team: %s, want the folder idle under its id", state)
	}
	// And the left-over session never takes it back.
	for round := range 3 {
		if state := left(); state != "conflict_path" {
			t.Fatalf("round %d: the left-over session after the move: %s, want conflict_path", round, state)
		}
		if state := current(); state != "idle" {
			t.Fatalf("round %d: the session of the checkout's team: %s, want its folder idle", round, state)
		}
	}
	fake.Mu.Lock()
	if !slices.Equal(fake.Deletes, []string{earlier}) || fake.DeleteTries != 1 {
		t.Errorf("deletes = %v in %d tries, want the one move", fake.Deletes, fake.DeleteTries)
	}
	if len(fake.Folders) != 1 || fake.Folders[0].ID != now || !slices.Equal(fake.Folders[0].Devices, []engine.DeviceRef{{DeviceID: "NEWPEER"}}) {
		t.Errorf("folders = %+v, want the folder under the checkout's team's id with that team's peer alone", fake.Folders)
	}
	fake.Mu.Unlock()

	// The team file decides, and it decides both ways: a working tree
	// switched to a branch whose team file names the earlier team again
	// is that team's checkout, and a session of that team that is still
	// running moves the folder to it, once. docs/team-member/use/
	// sync-folders.md says so, and says to end such a session.
	writeTeamFile(t, root, earlierTeamRef)
	if state := left(); state != "idle" {
		t.Fatalf("the earlier team's session once the team file names its team again: %s, want the folder idle under its id", state)
	}
	for round := range 2 {
		if state := current(); state != "conflict_path" {
			t.Fatalf("round %d: the other team's session: %s, want conflict_path", round, state)
		}
		if state := left(); state != "idle" {
			t.Fatalf("round %d: the earlier team's session: %s, want its folder idle", round, state)
		}
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	if !slices.Equal(fake.Deletes, []string{earlier, now}) || fake.DeleteTries != 2 {
		t.Errorf("deletes = %v in %d tries, want one move each way", fake.Deletes, fake.DeleteTries)
	}
	if len(fake.Folders) != 1 || fake.Folders[0].ID != earlier || !slices.Equal(fake.Folders[0].Devices, []engine.DeviceRef{{DeviceID: "EARLIERPEER"}}) {
		t.Errorf("folders = %+v, want the folder under the id of the team the file names, with that team's peer alone", fake.Folders)
	}
}

// TestApplyMovesNoFolderThatIsNotAnEarlierTeams (work item 275): the path
// stays its holder's, `conflict_path` and nothing deleted or posted,
// whenever the entry there is not provably the same folder of this very
// checkout as an earlier team had it, the checkout's team file does not
// say the team that asks is the one it is on, or removing the entry would
// not let this id take the path. An entry of the checkout's own team is
// not this rule's: it is paused as a folder the project no longer lists,
// as it was before.
func TestApplyMovesNoFolderThatIsNotAnEarlierTeams(t *testing.T) {
	t.Parallel()
	earlier, now := testFolderID(earlierTeamRef, "brigade", ".brigade"), testFolderID(thisTeamRef, "brigade", ".brigade")
	theEarlierTeams := func(path, _ string) []engine.FolderConfig {
		return []engine.FolderConfig{{ID: earlier, Label: "brigade/.brigade", Path: path}}
	}
	names := func(ref string) func(*testing.T, string) {
		return func(t *testing.T, root string) {
			t.Helper()
			writeTeamFile(t, root, ref)
		}
	}
	for name, tc := range map[string]struct {
		held func(path, elsewhere string) []engine.FolderConfig
		// teamFile writes the checkout's team file; nil is one that names
		// the team that asks.
		teamFile   func(t *testing.T, root string)
		linked     bool
		failDelete bool
		paused     bool
	}{
		"a folder a person made": {
			held: func(path, _ string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: "by-hand", Label: "mine", Path: path}}
			},
		},
		"an id of Brigade's shape that its label does not prove": {
			held: func(path, _ string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: earlier, Label: "brigade/renamed", Path: path}}
			},
		},
		"another folder of the earlier team": {
			held: func(path, _ string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: testFolderID(earlierTeamRef, "brigade", "docs"), Label: "brigade/docs", Path: path}}
			},
		},
		"an entry of the checkout's own team": {
			held: func(path, _ string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: testFolderID(thisTeamRef, "renamed", ".brigade"), Label: "renamed/.brigade", Path: path}}
			},
			paused: true,
		},
		"this id is a second clone's": {
			held: func(path, elsewhere string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: earlier, Label: "brigade/.brigade", Path: path}, {ID: now, Label: "brigade/.brigade", Path: elsewhere}}
			},
		},
		"a person's folder holds the path too": {
			held: func(path, _ string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: earlier, Label: "brigade/.brigade", Path: path}, {ID: "by-hand", Label: "mine", Path: path}}
			},
		},
		"two earlier teams' entries hold the path": {
			held: func(path, _ string) []engine.FolderConfig {
				return []engine.FolderConfig{
					{ID: earlier, Label: "brigade/.brigade", Path: path},
					{ID: testFolderID("11111111", "brigade", ".brigade"), Label: "brigade/.brigade", Path: path},
				}
			},
		},
		"the earlier team's entry is a clone's that this folder is linked to": {
			held: func(_, elsewhere string) []engine.FolderConfig {
				return []engine.FolderConfig{{ID: earlier, Label: "brigade/.brigade", Path: elsewhere}}
			},
			linked: true,
		},
		"the checkout has no team file": {
			held:     theEarlierTeams,
			teamFile: func(*testing.T, string) {},
		},
		"the team file still names the earlier team": {
			held:     theEarlierTeams,
			teamFile: names(earlierTeamRef),
		},
		"the team file names a third team": {
			held:     theEarlierTeams,
			teamFile: names("11111111"),
		},
		"the team file is not a team file": {
			held: theEarlierTeams,
			teamFile: func(t *testing.T, root string) {
				t.Helper()
				writeFile(t, filepath.Join(root, ".brigade.json"), `{"team_ref": 7`)
			},
		},
		"the team file names no team": {
			held: theEarlierTeams,
			teamFile: func(t *testing.T, root string) {
				t.Helper()
				writeFile(t, filepath.Join(root, ".brigade.json"), `{"version":1,"team_ref":"----"}`)
			},
		},
		"the team file is one anybody on the machine can write": {
			held: theEarlierTeams,
			teamFile: func(t *testing.T, root string) {
				t.Helper()
				writeTeamFile(t, root, thisTeamRef)
				if err := os.Chmod(filepath.Join(root, ".brigade.json"), 0o666); err != nil { //nolint:gosec // G302: the mode under test
					t.Fatal(err)
				}
			},
		},
		"the team file is larger than a team file can be": {
			held: theEarlierTeams,
			teamFile: func(t *testing.T, root string) {
				t.Helper()
				writeFile(t, filepath.Join(root, ".brigade.json"), `{"team_ref":"`+thisTeamRef+`-0f0f-4f0f-8f0f-0f0f0f0f0f0f","pad":"`+strings.Repeat("x", 40<<10)+`"}`)
			},
		},
		"the team file is a directory": {
			held: theEarlierTeams,
			teamFile: func(t *testing.T, root string) {
				t.Helper()
				if err := os.Mkdir(filepath.Join(root, ".brigade.json"), 0o750); err != nil { //nolint:gosec // G301: the kind under test
					t.Fatal(err)
				}
			},
		},
		"the team file is a link to one": {
			held: theEarlierTeams,
			teamFile: func(t *testing.T, root string) {
				t.Helper()
				other := filepath.Join(filepath.Dir(root), "other")
				writeTeamFile(t, other, thisTeamRef)
				if err := os.Symlink(filepath.Join(other, ".brigade.json"), filepath.Join(root, ".brigade.json")); err != nil {
					t.Fatal(err)
				}
			},
		},
		"the removal is refused": {
			held:       theEarlierTeams,
			failDelete: true,
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			fake, srv := syncthingtest.New(t)
			d := testDeps(srv, "")
			stateDir, _ := runningHome(t)
			work := t.TempDir()
			root := filepath.Join(work, "brigade")
			path, elsewhere := filepath.Join(root, ".brigade"), filepath.Join(work, "clone-2", ".brigade")
			if err := os.MkdirAll(root, 0o750); err != nil { //nolint:gosec // G301: a checkout
				t.Fatal(err)
			}
			if tc.teamFile == nil {
				tc.teamFile = names(thisTeamRef)
			}
			tc.teamFile(t, root)
			if tc.linked {
				// This checkout's folder is a link to the other clone's.
				if err := os.MkdirAll(elsewhere, 0o750); err != nil { //nolint:gosec // G301: a project folder
					t.Fatal(err)
				}
				if err := os.Symlink(elsewhere, path); err != nil {
					t.Fatal(err)
				}
			}
			before := tc.held(path, elsewhere)
			fake.Folders = slices.Clone(before)
			fake.FailDelete = tc.failDelete
			req := map[string]any{
				"state_dir":  stateDir,
				"session_id": "now",
				"folders":    []map[string]string{{"id": now, "replaces": testLegacyID(thisTeamRef, ".brigade"), "path": path, "label": "brigade/.brigade"}},
				"peers":      []map[string]string{},
			}
			const rounds = 2
			entries, pauses, tries := 1, 0, 0
			if tc.paused {
				entries, pauses = 2, 1
			}
			if tc.failDelete {
				tries = rounds
			}
			for round := range rounds {
				res := mustOK(t, invoke(t, d, "apply", req), "apply")
				fs := res["folders"].([]any)
				if len(fs) != entries || fs[0].(map[string]any)["id"] != now || fs[0].(map[string]any)["state"] != "conflict_path" {
					t.Fatalf("round %d: apply folders = %v, want this id conflict_path", round, fs)
				}
				if tc.paused && fs[1].(map[string]any)["state"] != "paused" {
					t.Fatalf("round %d: apply folders = %v, want the checkout's other entry paused", round, fs)
				}
			}
			fake.Mu.Lock()
			defer fake.Mu.Unlock()
			if len(fake.Deletes) != 0 || fake.DeleteTries != tries || fake.Pauses != pauses || fake.FolderPosts != 0 {
				t.Errorf("deletes %v in %d tries, pauses %d, posts %d; want none in %d, %d and none", fake.Deletes, fake.DeleteTries, fake.Pauses, fake.FolderPosts, tries, pauses)
			}
			for _, b := range before {
				if !slices.ContainsFunc(fake.Folders, func(c engine.FolderConfig) bool { return c.ID == b.ID && c.Path == b.Path && c.Paused == tc.paused }) {
					t.Errorf("folder %s at %s did not stay where it was: %+v", b.ID, b.Path, fake.Folders)
				}
			}
		})
	}
}

// TestApplyMovesNoFolderOutsideItsCheckout (work item 275): a folder
// whose name climbs out of its checkout ("../shared") can be the folder
// of two repositories at one path, each on a team of its own, and which
// checkout the entry there belongs to cannot be told from its path. It is
// never moved: the second repository is told `conflict_path`, as before,
// though its own team file names the team that asks.
func TestApplyMovesNoFolderOutsideItsCheckout(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	work := t.TempDir()
	shared := filepath.Join(work, "shared")
	writeTeamFile(t, filepath.Join(work, "a"), earlierTeamRef)
	writeTeamFile(t, filepath.Join(work, "b"), thisTeamRef)
	// Wherever a team file might be looked for, it names the team that asks.
	writeTeamFile(t, work, thisTeamRef)
	writeTeamFile(t, shared, thisTeamRef)
	held := engine.FolderConfig{ID: testFolderID(earlierTeamRef, "a", "../shared"), Label: "a/../shared", Path: shared, Devices: []engine.DeviceRef{{DeviceID: "SERVER"}}}
	fake.Devices = []engine.DeviceConfig{{DeviceID: "SERVER"}}
	fake.Folders = []engine.FolderConfig{held}
	asks := testFolderID(thisTeamRef, "b", "../shared")
	for round := range 2 {
		res := mustOK(t, invoke(t, d, "apply", map[string]any{
			"state_dir": stateDir, "session_id": "b",
			"folders": []map[string]string{{"id": asks, "replaces": testLegacyID(thisTeamRef, "../shared"), "path": shared, "label": "b/../shared"}},
			"peers":   []map[string]string{},
		}), "apply")
		if fs := res["folders"].([]any); len(fs) != 1 || fs[0].(map[string]any)["id"] != asks || fs[0].(map[string]any)["state"] != "conflict_path" {
			t.Fatalf("round %d: apply folders = %v, want conflict_path", round, fs)
		}
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	if fake.DeleteTries != 0 || fake.Pauses != 0 || fake.FolderPosts != 0 {
		t.Errorf("%d delete tries, %d pauses, %d posts; want none", fake.DeleteTries, fake.Pauses, fake.FolderPosts)
	}
	if len(fake.Folders) != 1 || fake.Folders[0].ID != held.ID || fake.Folders[0].Path != shared || fake.Folders[0].Paused || len(fake.Folders[0].Devices) != 1 {
		t.Errorf("the other repository's folder = %+v, want it as it was", fake.Folders)
	}
}

// TestApplyRejectsAFolderItCannotCreate: a folder whose directory cannot
// be made is `rejected`, and the rest of the apply goes on.
func TestApplyRejectsAFolderItCannotCreate(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	d := testDeps(srv, "")
	stateDir, _ := runningHome(t)
	root := t.TempDir()
	writeFile(t, filepath.Join(root, "a-file"), "not a directory")
	req := map[string]any{
		"state_dir": stateDir,
		"folders": []map[string]string{
			{"id": "brigade-aaaa-1111", "path": filepath.Join(root, "a-file", "sub"), "label": "repo/a-file/sub"},
			{"id": "brigade-aaaa-2222", "path": filepath.Join(root, "docs"), "label": "repo/docs"},
		},
		"peers": []map[string]string{},
	}
	res := mustOK(t, invoke(t, d, "apply", req), "apply")
	fs := res["folders"].([]any)
	if len(fs) != 2 || fs[0].(map[string]any)["state"] != "rejected" || fs[1].(map[string]any)["state"] != "idle" {
		t.Errorf("apply folders = %v, want rejected then idle", fs)
	}
	fake.Mu.Lock()
	defer fake.Mu.Unlock()
	if len(fake.Folders) != 1 || fake.Folders[0].ID != "brigade-aaaa-2222" {
		t.Errorf("folders = %+v, want the creatable one alone", fake.Folders)
	}
}

// TestAttachRecordsItsHolderAndPrunesDeadRefs: attach keeps the request's
// pid (with its start token) in refs/<session_id>; every attach and
// detach prunes a ref whose holder is gone or is another incarnation of
// its pid, and keeps a ref with no pid, an unreadable one, and a live
// holder's. The last live ref's detach then stops the instance.
func TestAttachRecordsItsHolderAndPrunesDeadRefs(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	stateDir, daemon := runningHome(t)
	fake.OnShutdown = func() { _ = syscall.Kill(daemon, syscall.SIGTERM) }
	refs := filepath.Join(stateDir, "sync", "syncthing", "refs")
	dead := exec.CommandContext(t.Context(), "/usr/bin/true")
	if err := dead.Run(); err != nil {
		t.Fatal(err)
	}
	live := testutil.NewSleeper(t)
	liveInfo, err := procutil.Lookup(live)
	if err != nil {
		t.Fatal(err)
	}
	writeFile(t, filepath.Join(refs, "dead"), strconv.Itoa(dead.Process.Pid)+"\n")
	writeFile(t, filepath.Join(refs, "reused"), strconv.Itoa(testutil.NewSleeper(t))+" 1.000000\n")
	writeFile(t, filepath.Join(refs, "live"), strconv.Itoa(live)+" "+liveInfo.StartToken+"\n")
	writeFile(t, filepath.Join(refs, "nopid"), "")
	writeFile(t, filepath.Join(refs, "garbage"), "not a pid\n")
	d := testDeps(srv, "")

	o := invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s1", "pid": -4})
	if o.exit != 3 || o.env.Error.Details["field"] != "pid" {
		t.Fatalf("a negative pid: exit %d, stdout %q", o.exit, o.stdout)
	}
	mustOK(t, invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s1", "pid": os.Getpid()}), "attach")
	self, err := procutil.Lookup(os.Getpid())
	if err != nil {
		t.Fatal(err)
	}
	if got := readFile(t, filepath.Join(refs, "s1")); got != strconv.Itoa(os.Getpid())+" "+self.StartToken+"\n" {
		t.Errorf("refs/s1 = %q, want the holder's pid and start token", got)
	}
	names := func() []string {
		t.Helper()
		entries, err := os.ReadDir(refs)
		if err != nil {
			t.Fatal(err)
		}
		var out []string
		for _, e := range entries {
			out = append(out, e.Name())
		}
		return out
	}
	if got := names(); !slices.Equal(got, []string{"garbage", "live", "nopid", "s1"}) {
		t.Fatalf("refs after attach = %v, want the dead and reused holders pruned", got)
	}

	// The live holder dies without detaching; s1's detach prunes it.
	if err := syscall.Kill(live, syscall.SIGKILL); err != nil {
		t.Fatal(err)
	}
	testutil.Eventually(t, hangCatcher, 20*time.Millisecond, func() bool { return !engine.Alive(live, "") })
	if res := mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "s1", "pid": os.Getpid()}), "detach"); res["stopped"] != false {
		t.Fatalf("detach with pid-less refs left: %v", res)
	}
	if got := names(); !slices.Equal(got, []string{"garbage", "nopid"}) {
		t.Fatalf("refs after detach = %v, want only the refs no pid can prune", got)
	}
	mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "garbage"}), "detach")
	if res := mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "nopid"}), "detach"); res["stopped"] != true {
		t.Fatalf("the last detach: %v", res)
	}
}

// TestAttachGivesTheInstanceItsOwnListenPort: attach picks a free port,
// keeps it in listen-port, and sets options.listenAddresses to TCP and
// QUIC on it plus the dynamic relay pool — through one PATCH, and none
// when they already match; a kept port survives the next attach.
func TestAttachGivesTheInstanceItsOwnListenPort(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	stateDir, _ := runningHome(t)
	fake.Listen = []string{"default"}
	d := testDeps(srv, "")
	mustOK(t, invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "attach")
	kept := strings.TrimSpace(readFile(t, filepath.Join(stateDir, "sync", "syncthing", "listen-port")))
	port, err := strconv.Atoi(kept)
	if err != nil || port <= 0 || port >= 65536 || port == 22000 {
		t.Fatalf("listen-port = %q, want a port of the instance's own", kept)
	}
	want := []string{"tcp://0.0.0.0:" + kept, "quic://0.0.0.0:" + kept, "dynamic+https://relays.syncthing.net/endpoint"}
	check := func(sets int) {
		t.Helper()
		fake.Mu.Lock()
		defer fake.Mu.Unlock()
		if !slices.Equal(fake.Listen, want) || fake.ListenSets != sets {
			t.Fatalf("listenAddresses = %v after %d PATCHes, want %v after %d", fake.Listen, fake.ListenSets, want, sets)
		}
	}
	check(1)
	mustOK(t, invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s2"}), "attach")
	check(1)
	if got := strings.TrimSpace(readFile(t, filepath.Join(stateDir, "sync", "syncthing", "listen-port"))); got != kept {
		t.Errorf("listen-port moved from %s to %s while the instance ran", kept, got)
	}
	// Someone changed it by hand: the next attach sets it back.
	fake.Mu.Lock()
	fake.Listen = []string{"default"}
	fake.Mu.Unlock()
	mustOK(t, invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "attach")
	check(2)
}

func TestApplyAndStatusNeedARunningDaemon(t *testing.T) {
	t.Parallel()
	_, srv := syncthingtest.New(t)
	o := invoke(t, testDeps(srv, ""), "apply", map[string]any{"state_dir": t.TempDir(), "folders": []any{}, "peers": []any{}})
	if o.exit != 9 || o.env.Error.Details["reason"] != "not_running" {
		t.Errorf("apply with no daemon: exit %d, stdout %q", o.exit, o.stdout)
	}
}

func TestStatusReportsFoldersAndPeers(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	stateDir, _ := runningHome(t)
	fake.Devices = []engine.DeviceConfig{{DeviceID: "PEERONE"}}
	fake.Connected["PEERONE"] = true
	fake.Folders = []engine.FolderConfig{{ID: "brigade-x", Path: "/somewhere"}}
	res := mustOK(t, invoke(t, testDeps(srv, ""), "status", map[string]any{"state_dir": stateDir}), "status")
	if res["running"] != true || res["peer"] != syncthingtest.ID {
		t.Errorf("status = %v", res)
	}
	folders, peers := res["folders"].([]any), res["peers"].([]any)
	if len(folders) != 1 || folders[0].(map[string]any)["path"] != "/somewhere" || folders[0].(map[string]any)["state"] != "idle" {
		t.Errorf("status folders = %v", folders)
	}
	if len(peers) != 1 || peers[0].(map[string]any)["peer"] != "PEERONE" || peers[0].(map[string]any)["connected"] != true {
		t.Errorf("status peers = %v (the instance's own device must not be listed)", peers)
	}
}

func TestDetachStopsOnlyWithTheLastSession(t *testing.T) {
	t.Parallel()
	for _, failStop := range []bool{false, true} {
		fake, srv := syncthingtest.New(t)
		stateDir, pid := runningHome(t)
		home := filepath.Join(stateDir, "sync", "syncthing")
		writeFile(t, filepath.Join(home, "refs", "s1"), "")
		writeFile(t, filepath.Join(home, "refs", "s2"), "")
		fake.FailStop = failStop
		fake.OnShutdown = func() { _ = syscall.Kill(pid, syscall.SIGTERM) }
		d := testDeps(srv, "")
		if res := mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "detach"); res["stopped"] != false {
			t.Errorf("detach with a session left: %v", res)
		}
		if !engine.Alive(pid, "") {
			t.Fatal("the daemon died while a session still referenced it")
		}
		if res := mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "s2"}), "detach"); res["stopped"] != true {
			t.Errorf("last detach: %v", res)
		}
		testutil.Eventually(t, hangCatcher, 20*time.Millisecond, func() bool { return !engine.Alive(pid, "") })
		if _, err := os.Stat(filepath.Join(home, "daemon.pid")); !errors.Is(err, os.ErrNotExist) {
			t.Errorf("daemon.pid survived the last detach: %v", err)
		}
		fake.Mu.Lock()
		if fake.Shutdowns != 1 {
			t.Errorf("failStop=%v: %d shutdown calls, want 1", failStop, fake.Shutdowns)
		}
		fake.Mu.Unlock()
		// Detaching again is harmless (idempotent).
		if res := mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "s2"}), "detach"); res["stopped"] != true {
			t.Errorf("repeat detach: %v", res)
		}
	}
}

// fakeSyncthing is the fixture standing in for the real binary: it parses
// --home and --gui-address as `syncthing serve` would, counts its starts,
// writes a line to its output, writes config.xml after a delay (so the
// adapter's wait is exercised), then becomes a long sleep (exec keeps the
// pid and its start token, as the pidfile expects). mode "noconfig" never
// writes config.xml; "exit" dies at once; "child" also runs a background
// child in its process group, as `syncthing serve`'s monitor does, and
// records its pid in <home>/child.pid.
func fakeSyncthing(t *testing.T, mode string) string {
	t.Helper()
	script := `home=""; gui=""
while [ $# -gt 0 ]; do
  case "$1" in
    --home) home=$2; shift ;;
    --gui-address) gui=$2; shift ;;
  esac
  shift
done
echo start >> "$home/starts"
printf '%s\n' "$gui" > "$home/gui-address"
echo "fake syncthing starting"
[ "` + mode + `" = exit ] && exit 3
if [ "` + mode + `" = child ]; then
  sleep 300 &
  echo $! > "$home/child.pid"
fi
sleep 0.3
if [ "` + mode + `" != noconfig ]; then
  printf '<configuration version="37"><gui enabled="true"><address>%s</address><apikey>%s</apikey></gui></configuration>\n' "$gui" "` + syncthingtest.Key + `" > "$home/config.xml.tmp"
  mv "$home/config.xml.tmp" "$home/config.xml"
fi
exec sleep 300
`
	path := filepath.Join(t.TempDir(), "fake-syncthing.sh")
	writeFile(t, path, script)
	return path
}

// killDaemon is a cleanup: whatever daemon.pid names dies with the test.
func killDaemon(t *testing.T, home string) {
	t.Helper()
	t.Cleanup(func() {
		raw, err := os.ReadFile(filepath.Join(home, "daemon.pid"))
		if err != nil {
			return
		}
		pidText, _, _ := strings.Cut(strings.TrimSpace(string(raw)), " ")
		if pid, err := strconv.Atoi(pidText); err == nil && pid > 0 {
			_ = syscall.Kill(pid, syscall.SIGKILL)
		}
	})
}

func daemonPID(t *testing.T, home string) int {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(home, "daemon.pid"))
	if err != nil {
		t.Fatalf("daemon.pid: %v", err)
	}
	pidText, _, _ := strings.Cut(strings.TrimSpace(string(raw)), " ")
	pid, err := strconv.Atoi(pidText)
	if err != nil {
		t.Fatal(err)
	}
	return pid
}

func TestAttachStartsOneDaemonAndTheLastDetachStopsIt(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	stateDir := t.TempDir()
	home := filepath.Join(stateDir, "sync", "syncthing")
	killDaemon(t, home)
	fake.OnShutdown = func() { _ = syscall.Kill(daemonPID(t, home), syscall.SIGTERM) }
	d := testDeps(srv, fakeSyncthing(t, ""))

	res := mustOK(t, invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "attach")
	if res["peer"] != syncthingtest.ID {
		t.Errorf("attach peer = %v, want the fake myID", res["peer"])
	}
	first := daemonPID(t, home)
	if !engine.Alive(first, "") {
		t.Fatal("the daemon is not running after attach")
	}
	fi, err := os.Stat(home)
	if err != nil || fi.Mode().Perm() != 0o700 {
		t.Errorf("home mode = %v (%v), want 0700", fi.Mode().Perm(), err)
	}
	port := strings.TrimSpace(readFile(t, filepath.Join(home, "port")))
	if got := strings.TrimSpace(readFile(t, filepath.Join(home, "gui-address"))); got != "127.0.0.1:"+port {
		t.Errorf("--gui-address = %q, want 127.0.0.1:%s (the kept port, loopback only)", got, port)
	}
	if !strings.Contains(readFile(t, filepath.Join(home, "syncthing.log")), "fake syncthing starting") {
		t.Error("the daemon's output did not reach syncthing.log")
	}

	// A second session joins the running daemon; nothing new starts.
	mustOK(t, invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s2"}), "attach")
	if daemonPID(t, home) != first || strings.Count(readFile(t, filepath.Join(home, "starts")), "start") != 1 {
		t.Error("a second attach started a second daemon")
	}
	if res := mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "detach"); res["stopped"] != false || !engine.Alive(first, "") {
		t.Errorf("first detach: %v, daemon alive %v", res, engine.Alive(first, ""))
	}
	if res := mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "s2"}), "detach"); res["stopped"] != true {
		t.Errorf("last detach: %v", res)
	}
	if engine.Alive(first, "") {
		t.Error("the daemon survived the last detach")
	}

	// The next attach starts a fresh daemon on the SAME kept port.
	mustOK(t, invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s3"}), "attach")
	if got := strings.TrimSpace(readFile(t, filepath.Join(home, "port"))); got != port {
		t.Errorf("port = %s after a restart, want the kept %s", got, port)
	}
	if daemonPID(t, home) == first {
		t.Error("no new daemon after the restart")
	}
}

// TestAFailedShutdownSignalsTheDaemonsProcessGroup: when the REST
// shutdown fails, the last detach signals the daemon's whole process
// group, so a child holding the sockets stops with the monitor.
func TestAFailedShutdownSignalsTheDaemonsProcessGroup(t *testing.T) {
	t.Parallel()
	fake, srv := syncthingtest.New(t)
	fake.FailStop = true
	stateDir := t.TempDir()
	home := filepath.Join(stateDir, "sync", "syncthing")
	killDaemon(t, home)
	d := testDeps(srv, fakeSyncthing(t, "child"))
	mustOK(t, invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "attach")
	daemon := daemonPID(t, home)
	child, err := strconv.Atoi(strings.TrimSpace(readFile(t, filepath.Join(home, "child.pid"))))
	if err != nil || !engine.Alive(child, "") {
		t.Fatalf("the fake's child is not running (%v)", err)
	}
	t.Cleanup(func() { _ = syscall.Kill(child, syscall.SIGKILL) })
	// The daemon was started by this process: reap it when it dies, as
	// init does for a real one, so its group empties.
	go func() {
		var ws syscall.WaitStatus
		_, _ = syscall.Wait4(daemon, &ws, 0, nil)
	}()
	if res := mustOK(t, invoke(t, d, "detach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "detach"); res["stopped"] != true {
		t.Errorf("last detach: %v", res)
	}
	testutil.Eventually(t, hangCatcher, 20*time.Millisecond, func() bool { return !engine.Alive(daemon, "") && !engine.Alive(child, "") })
}

func TestAttachReplacesAStalePidfile(t *testing.T) {
	t.Parallel()
	for name, content := range map[string]func(t *testing.T) string{
		// No such process.
		"dead": func(t *testing.T) string {
			t.Helper()
			cmd := exec.CommandContext(t.Context(), "/usr/bin/true")
			if err := cmd.Run(); err != nil {
				t.Fatal(err)
			}
			return strconv.Itoa(cmd.Process.Pid) + " 1.000000\n"
		},
		// A live process, but not the incarnation that was recorded: the
		// kernel reused the pid.
		"reused": func(t *testing.T) string {
			t.Helper()
			return strconv.Itoa(testutil.NewSleeper(t)) + " 1.000000\n"
		},
		"garbage": func(*testing.T) string { return "not a pid\n" },
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			_, srv := syncthingtest.New(t)
			stateDir := t.TempDir()
			home := filepath.Join(stateDir, "sync", "syncthing")
			if err := os.MkdirAll(home, 0o700); err != nil {
				t.Fatal(err)
			}
			writeFile(t, filepath.Join(home, "daemon.pid"), content(t))
			killDaemon(t, home)
			mustOK(t, invoke(t, testDeps(srv, fakeSyncthing(t, "")), "attach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "attach")
			if !engine.Alive(daemonPID(t, home), "") || strings.Count(readFile(t, filepath.Join(home, "starts")), "start") != 1 {
				t.Error("a stale pidfile did not lead to exactly one fresh start")
			}
		})
	}
}

func TestAttachFailures(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		mode, reason string
	}{
		{"missing", "syncthing_not_found"},
		{"exit", "syncthing_exited"},
		{"noconfig", "start_timeout"},
	} {
		t.Run(tc.mode, func(t *testing.T) {
			t.Parallel()
			_, srv := syncthingtest.New(t)
			stateDir := t.TempDir()
			home := filepath.Join(stateDir, "sync", "syncthing")
			killDaemon(t, home)
			script := ""
			if tc.mode != "missing" {
				script = fakeSyncthing(t, tc.mode)
			}
			d := testDeps(srv, script)
			d.StartWait = hangCatcher
			if tc.mode == "noconfig" {
				// This one never says where it listens and never ends, so that the
				// time is over is all that can happen, on any machine.
				d.StartWait = time.Second
			}
			o := invoke(t, d, "attach", map[string]any{"state_dir": stateDir, "session_id": "s1"})
			if o.exit != 9 || o.env.Error.Code != "unavailable" || o.env.Error.Details["reason"] != tc.reason {
				t.Fatalf("exit %d, stdout %q, want unavailable/%s", o.exit, o.stdout, tc.reason)
			}
			if _, err := os.Stat(filepath.Join(home, "refs", "s1")); !errors.Is(err, os.ErrNotExist) {
				t.Error("a failed attach left its ref behind")
			}
			if tc.mode == "noconfig" {
				pid := daemonPID(t, home)
				testutil.Eventually(t, hangCatcher, 20*time.Millisecond, func() bool { return !engine.Alive(pid, "") })
			}
		})
	}
}

func TestAStartTruncatesAnOversizedLog(t *testing.T) {
	t.Parallel()
	_, srv := syncthingtest.New(t)
	stateDir := t.TempDir()
	home := filepath.Join(stateDir, "sync", "syncthing")
	if err := os.MkdirAll(home, 0o700); err != nil {
		t.Fatal(err)
	}
	writeFile(t, filepath.Join(home, "syncthing.log"), strings.Repeat("x", engine.MaxLogBytes+1))
	killDaemon(t, home)
	mustOK(t, invoke(t, testDeps(srv, fakeSyncthing(t, "")), "attach", map[string]any{"state_dir": stateDir, "session_id": "s1"}), "attach")
	if got := readFile(t, filepath.Join(home, "syncthing.log")); len(got) > 1024 || !strings.Contains(got, "fake syncthing starting") {
		t.Errorf("syncthing.log is %d bytes after the start, want only the new output", len(got))
	}
}

func readFile(t *testing.T, path string) string {
	t.Helper()
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}
