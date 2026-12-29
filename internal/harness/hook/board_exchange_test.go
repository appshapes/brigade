//go:build !windows

package hook

import (
	"encoding/json/v2"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
)

// registerAt is a registration with a server that does capabilities.
func registerAt(t *testing.T, resumed bool, capabilities ...string) fakeadapter.Response {
	t.Helper()
	var result adapterclient.RegisterResult
	if err := json.Unmarshal(registerDoc("brigade-sess-1", "x", resumed), &result); err != nil {
		t.Fatal(err)
	}
	result.ServerCapabilities = capabilities
	return okResp(mustJSON(result))
}

// TestTheBoardOfATeamOnAServerThatKeepsBoards (work item 584): the session
// has the board's folder whatever file sync is, and its line says where the
// board comes from; no board, or no such server, leaves everything as it
// was.
func TestTheBoardOfATeamOnAServerThatKeepsBoards(t *testing.T) {
	t.Parallel()
	const (
		words = "the team's Brigade Board of work items (`brigade work-item list`)"
		off   = "; " + words + " comes through the team's Brigade server."
		on    = "; the board comes through the team's Brigade server too."
	)
	keeps := []string{"team.admin", protocol.CapabilityBoardExchange}
	for name, tc := range map[string]struct {
		capabilities []string
		members      string
		option       string
		missing      string
		adapter      string // frozen
		exchanged    bool
		want         string
	}{
		"the board alone":           {keeps, `,"sync":{"board":true}`, "", "", "syncthing", true, "Brigade: file sync on: " + words + " through syncthing" + on},
		"beside a folder":           {keeps, `,"sync":{"folders":["docs"],"board":true}`, "", "", "syncthing", true, "Brigade: file sync on: 1 folder(s) and " + words + " through syncthing" + on},
		"the sync option off":       {keeps, `,"sync":{"folders":["docs"],"board":true}`, "off", "", "", true, "Brigade: file sync off (the sync option is off)" + off},
		"a team with no board":      {keeps, `,"sync":{"folders":["docs"]}`, "", "", "syncthing", false, "Brigade: file sync on: 1 folder(s) through syncthing."},
		"a team with no sync":       {keeps, ``, "", "", "", false, ""},
		"a server that keeps none":  {[]string{"team.admin"}, `,"sync":{"board":true}`, "", "", "syncthing", false, "Brigade: file sync on: " + words + " through syncthing."},
		"such a server, option off": {nil, `,"sync":{"board":true}`, "off", "", "", false, "Brigade: file sync off (the sync option is off)."},
		// No Syncthing here (work item 741): the line promises what the server
		// brings and nothing else.
		"no syncthing":                 {keeps, `,"sync":{"board":true}`, "", "syncthing", "syncthing", true, "Brigade: file sync off (syncthing is not on PATH)" + off},
		"no syncthing, a folder alone": {keeps, `,"sync":{"folders":["docs"]}`, "", "syncthing", "syncthing", false, "Brigade: file sync off (syncthing is not on PATH)."},
		"no syncthing and no server":   {nil, `,"sync":{"folders":["docs"],"board":true}`, "", "syncthing", "syncthing", false, "Brigade: " + words + " is on this machine alone, and no teammate sees it: file sync cannot run here (syncthing is not on PATH), and the team is on no Brigade server, which would keep the board. Install syncthing, and sessions that start after that share the board."},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			f.syncMissing = tc.missing
			f.useSeam(map[string][]fakeadapter.Response{"session register": {registerAt(t, false, tc.capabilities...)}})
			f.writeTeamFile(tc.members)
			var extra []string
			if tc.option != "" {
				extra = append(extra, config.OptionSync+"="+tc.option)
			}
			exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup"), extra...)
			if exit != 0 {
				t.Fatalf("exit %d: %s", exit, errOut)
			}
			got := lines(out)
			if tc.want == "" && len(got) != 1 || tc.want != "" && (len(got) != 2 || got[1] != tc.want) {
				t.Fatalf("lines = %q\nwant the context line then %q", got, tc.want)
			}
			m := f.mustMap()
			folder := ""
			if tc.exchanged || tc.adapter != "" && strings.Contains(tc.members, "board") {
				folder = foldersync.BoardPath(f.stateDir, "team-1")
			}
			if m.BoardExchange != tc.exchanged || m.BoardFolder != folder || m.SyncAdapter != tc.adapter {
				t.Fatalf("the map: exchange %v, folder %q, adapter %q", m.BoardExchange, m.BoardFolder, m.SyncAdapter)
			}
		})
	}
}

// TestASessionThatGoesOnKeepsItsExchange: /clear makes no registration, so
// whether the server keeps boards is what the session's own registration
// said; the watcher is left alone. The board turned off ends it, through a
// new watcher.
func TestASessionThatGoesOnKeepsItsExchange(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	seam := f.useSeam(map[string][]fakeadapter.Response{
		"session register":  {registerAt(t, false, protocol.CapabilityBoardExchange)},
		"session heartbeat": {okResp(heartbeatDoc())},
	})
	f.writeTeamFile(`,"sync":{"board":true}`)
	start := func(source string) []string {
		t.Helper()
		exit, out, errOut := f.run(SubSessionStart, f.startDoc(source), config.OptionSync+"=off")
		if exit != 0 {
			t.Fatalf("exit %d: %s", exit, errOut)
		}
		return lines(out)
	}
	first := start("startup")
	spawned := f.spawner.count()
	second := start("clear")
	if m := f.mustMap(); !m.BoardExchange || m.BoardFolder == "" || f.spawner.count() != spawned {
		t.Fatalf("after /clear: exchange %v, folder %q, %d watchers started where there were %d", m.BoardExchange, m.BoardFolder, f.spawner.count(), spawned)
	}
	if len(first) != 2 || !slices.Contains(second, first[1]) {
		t.Fatalf("the board's line is gone: %q, then %q", first, second)
	}
	f.writeTeamFile(`,"sync":{"board":false}`)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	start("clear")
	if m := f.mustMap(); m.BoardExchange || m.BoardFolder != "" || f.spawner.count() != spawned+1 {
		t.Fatalf("after the board was turned off: exchange %v, folder %q, %d watchers", m.BoardExchange, m.BoardFolder, f.spawner.count())
	}
	if n := strings.Count(strings.Join(seam.verbs(), ","), "session register"); n != 1 {
		t.Fatalf("%d registrations", n)
	}
}

// TestASessionKeepsWhoItsMemberIs (work item 585): the person's id a
// registration answers is in the session's map, and stays there over
// /clear, which registers nothing; a member the server ties to nobody has
// none.
func TestASessionKeepsWhoItsMemberIs(t *testing.T) {
	t.Parallel()
	for _, id := range []string{"0123456789abcdef", ""} {
		f := newFixture(t)
		f.spawner.watcherPID = testutil.NewSleeper(t)
		var result adapterclient.RegisterResult
		if err := json.Unmarshal(registerDoc("brigade-sess-1", "x", false), &result); err != nil {
			t.Fatal(err)
		}
		result.PersonID = id
		f.useSeam(map[string][]fakeadapter.Response{
			"session register":  {okResp(mustJSON(result))},
			"session heartbeat": {okResp(heartbeatDoc())},
		})
		f.writeTeamFile("")
		for _, source := range []string{"startup", "clear"} {
			if exit, _, errOut := f.run(SubSessionStart, f.startDoc(source)); exit != 0 {
				t.Fatalf("exit %d: %s", exit, errOut)
			}
			if m := f.mustMap(); m.PersonID != id {
				t.Errorf("after %s the map has the person %q, want %q", source, m.PersonID, id)
			}
		}
	}
}

// TestAKeptSessionSaysThatItsBoardIsNotShared: a start that keeps the session
// says what the start that made it found, from the map, and a Syncthing on
// the PATH of the later start changes nothing for the watcher.
func TestAKeptSessionSaysThatItsBoardIsNotShared(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	r := &run{deps: f.deps, environ: f.env()}
	m := &sessionmap.ByPID{SyncAdapter: "syncthing", SyncMissing: "syncthing", BoardFolder: "/board", AdapterCommand: []string{sessionmap.BundledRestCommand}}
	const alone = "is on this machine alone, and no teammate sees it: the team's server kept no board when this session started"
	if got := r.keptSyncLine(facts{stateDir: t.TempDir()}, m, true); !strings.Contains(got, alone) {
		t.Errorf("kept on an older server: %q", got)
	}
	m.BoardExchange = true
	if got := r.keptSyncLine(facts{stateDir: t.TempDir()}, m, true); strings.Contains(got, "alone") || !strings.Contains(got, "syncthing is not on PATH") {
		t.Errorf("kept with its board on the server: %q", got)
	}
}
