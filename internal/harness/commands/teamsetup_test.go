//go:build !windows

package commands

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"sort"
	"strings"
	"testing"
	"time"

	json "encoding/json/v2"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/account"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/harness/teamstore/write"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
)

// The P7-5 roster: the rebuilt create/join against the spawn recorder,
// the secret gates, and the terminal resolution chain — every test
// written against the bridge-free paths so P7-7's bridge deletion
// cannot orphan them.

const (
	setupTeamRef = "t_9"
	setupSecret  = "brg1." + setupTeamRef + ".join-secret-value-123"
)

// mkCheckout creates a plain-clone checkout and returns its toplevel.
func mkCheckout(t *testing.T, root string) string {
	t.Helper()
	top := filepath.Join(root, "checkout")
	//nolint:gosec // G301: an ordinary checkout tree
	if err := os.MkdirAll(filepath.Join(top, ".git"), 0o755); err != nil {
		t.Fatal(err)
	}
	return top
}

// writeCheckoutFile puts the fixture's .brigade.json at the toplevel:
// the bundled adapter, the fixture backend, team ` + "`t_9`" + `.
func writeCheckoutFile(t *testing.T, top string) {
	t.Helper()
	doc := `{"version":1,"adapter":"supabase","url":"https://abc.supabase.co","publishable_key":"sb_publishable_x","team_ref":"` + setupTeamRef + `","team_name":"devs"}`
	//nolint:gosec // G306: a committed team file IS 0644
	if err := os.WriteFile(filepath.Join(top, teamfile.FileName), []byte(doc), 0o644); err != nil {
		t.Fatal(err)
	}
}

// storeHash fingerprints the config dir tree so a declined gate can be
// shown to write nothing.
func storeHash(t *testing.T, dir string) string {
	t.Helper()
	h := sha256.New()
	var paths []string
	_ = filepath.WalkDir(dir, func(p string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			paths = append(paths, p)
		}
		return nil
	})
	sort.Strings(paths)
	for _, p := range paths {
		b, _ := os.ReadFile(p)
		h.Write([]byte(p))
		h.Write(b)
	}
	return hex.EncodeToString(h.Sum(nil))
}

func TestTeamCreateWritesFileBindingAndPin(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	secretFile := filepath.Join(f.dirs.Root, "team.secret")
	f.rec.on("profile init", answer{result: `{"profile":"x","initialized":true}`})
	f.rec.on("team create", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_1"}`})

	iv := f.inv(f.terminalEnv(), "", "create", "--url", "https://abc.supabase.co",
		"--key", "sb_publishable_x", "--name", "devs", "--secret-file", secretFile)
	iv.Deps.Getwd = func() (string, error) { return top, nil }
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	// The committed file: 0644, the six public fields, at the toplevel.
	path := filepath.Join(top, teamfile.FileName)
	fi, err := os.Lstat(path)
	if err != nil {
		t.Fatal(err)
	}
	if fi.Mode().Perm() != 0o644 {
		t.Fatalf("team file mode = %o, want 0644", fi.Mode().Perm())
	}
	parsed, err := teamfile.Parse(path)
	if err != nil {
		t.Fatal(err)
	}
	if parsed.TeamRef != setupTeamRef || parsed.Adapter != "supabase" {
		t.Fatalf("team file = %+v", parsed)
	}
	// The binding under the derived key, backend members patched.
	key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	b, err := teamstore.LoadBinding(f.dirs.BrigadeConfig, key)
	if err != nil {
		t.Fatal(err)
	}
	if b.URL != "https://abc.supabase.co" || b.PublishableKey != "sb_publishable_x" {
		t.Fatalf("binding backend not patched: %+v", b)
	}
	// The pin for this checkout.
	canon, _ := teamfile.Canonicalize(top)
	pin, ok, err := teamstore.LookupPin(f.dirs.BrigadeConfig, canon)
	if err != nil || !ok || pin.TeamRef != setupTeamRef {
		t.Fatalf("pin = %+v, %v, %v", pin, ok, err)
	}
	// The supabase dialect got the backend pair; create got --secret-file.
	if got := argvOf(f.rec.spec(t, 0)); !strings.Contains(got, "--url") || !strings.Contains(got, "--key") {
		t.Fatalf("profile init argv = %s, want the supabase backend pair", got)
	}
	if got := argvOf(f.rec.spec(t, 1)); !strings.Contains(got, "--secret-file "+secretFile) {
		t.Fatalf("team create argv = %s, want --secret-file", got)
	}
	// The human output ends with the honest next step.
	if out := f.out.String(); !strings.Contains(out, "git add "+teamfile.FileName) {
		t.Fatalf("output %q lacks the commit-and-push step", out)
	}
}

// argvOf joins a recorded spec's argv for substring asserts.
func argvOf(spec adapterkit.SpawnSpec) string { return strings.Join(spec.Argv, " ") }

func TestTeamCreateSecretFileRefusals(t *testing.T) { //nolint:tparallel // the subtests share one fixture and its spawn counter, in order
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	base := []string{"create", "--url", "https://x.co", "--key", "k", "--name", "n"}

	t.Run("missing is usage", func(t *testing.T) {
		iv := f.inv(f.terminalEnv(), "", base...)
		iv.Deps.Getwd = func() (string, error) { return top, nil }
		wantCode(t, Team(iv), protocol.CodeUsage, "")
	})
	t.Run("relative refuses before any work", func(t *testing.T) {
		iv := f.inv(f.terminalEnv(), "", append(base, "--secret-file", "team.secret")...)
		iv.Deps.Getwd = func() (string, error) { return top, nil }
		before := f.rec.count()
		wantCode(t, Team(iv), protocol.CodeUsage, "")
		if f.rec.count() != before {
			t.Fatal("a relative --secret-file must refuse before any spawn")
		}
	})
	t.Run("another user's tilde refuses before any work", func(t *testing.T) {
		iv := f.inv(f.terminalEnv(), "", append(base, "--secret-file", "~someone/team.secret")...)
		iv.Deps.Getwd = func() (string, error) { return top, nil }
		before := f.rec.count()
		wantCode(t, Team(iv), protocol.CodeUsage, "")
		if f.rec.count() != before {
			t.Fatal("a ~user/ --secret-file must refuse before any spawn")
		}
	})
	t.Run("a tilde whose HOME is the toplevel refuses", func(t *testing.T) {
		iv := f.inv(f.terminalEnv("HOME="+top), "", append(base, "--secret-file", "~/team.secret")...)
		iv.Deps.Getwd = func() (string, error) { return top, nil }
		before := f.rec.count()
		wantCode(t, Team(iv), protocol.CodeUsage, "")
		if f.rec.count() != before {
			t.Fatal("a ~/ --secret-file inside the toplevel must refuse before any spawn")
		}
	})
	t.Run("inside the toplevel refuses", func(t *testing.T) {
		iv := f.inv(f.terminalEnv(), "", append(base, "--secret-file", filepath.Join(top, "sub", "team.secret"))...)
		iv.Deps.Getwd = func() (string, error) { return top, nil }
		before := f.rec.count()
		wantCode(t, Team(iv), protocol.CodeUsage, "")
		if f.rec.count() != before {
			t.Fatal("an in-toplevel --secret-file must refuse before any spawn")
		}
	})
	t.Run("outside a checkout refuses", func(t *testing.T) {
		outside := filepath.Join(f.dirs.Root, "not-a-repo")
		//nolint:gosec // G301: an ordinary directory
		if err := os.MkdirAll(outside, 0o755); err != nil {
			t.Fatal(err)
		}
		iv := f.inv(f.terminalEnv(), "", append(base, "--secret-file", filepath.Join(f.dirs.Root, "s"))...)
		iv.Deps.Getwd = func() (string, error) { return outside, nil }
		wantCode(t, Team(iv), protocol.CodeConfig, "")
	})
}

// TestTeamCreateTildeSecretFile: a `~/` --secret-file is HOME's file
// (card 130), and the adapter gets the expanded path.
func TestTeamCreateTildeSecretFile(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	f.rec.on("profile init", answer{result: `{"profile":"x","initialized":true}`})
	f.rec.on("team create", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_1"}`})

	iv := f.inv(f.terminalEnv(), "", "create", "--url", "https://abc.supabase.co",
		"--key", "sb_publishable_x", "--name", "devs", "--secret-file", "~/team.secret")
	iv.Deps.Getwd = func() (string, error) { return top, nil }
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if got := argvOf(f.rec.spec(t, 1)); !strings.Contains(got, "--secret-file "+filepath.Join(f.dirs.Home, "team.secret")) {
		t.Fatalf("team create argv = %s, want the ~/ path expanded against HOME", got)
	}
}

func TestExpandHome(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct{ path, home, want string }{
		{"~/team.secret", "/h", "/h/team.secret"},
		{"~/team.secret", "/h/", "/h/team.secret"},
		{"~/team.secret", "/", "/team.secret"},
		// Never Cleaned: the `..` refusal must still see the component.
		{"~/a/../team.secret", "/h", "/h/a/../team.secret"},
		{"~/team.secret", "", "~/team.secret"},
		{"~/team.secret", "h", "~/team.secret"},
		{"~someone/team.secret", "/h", "~someone/team.secret"},
		{"~", "/h", "~"},
		{"/abs/team.secret", "/h", "/abs/team.secret"},
		{"team.secret", "/h", "team.secret"},
	} {
		env := []string{"PATH=/usr/bin:/bin"}
		if tc.home != "" {
			env = append(env, "HOME="+tc.home)
		}
		if got := expandHome(tc.path, env); got != tc.want {
			t.Errorf("expandHome(%q, HOME=%q) = %q, want %q", tc.path, tc.home, got, tc.want)
		}
	}
}

func TestTeamCreateConflictAndForce(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeCheckoutFile(t, top)
	args := []string{"create", "--url", "https://abc.supabase.co", "--key", "sb_publishable_x",
		"--name", "devs", "--secret-file", filepath.Join(f.dirs.Root, "s")}
	iv := f.inv(f.terminalEnv(), "", args...)
	iv.Deps.Getwd = func() (string, error) { return top, nil }
	wantCode(t, Team(iv), protocol.CodeConflict, "")

	f.rec.on("profile init", answer{result: `{"ok":true}`})
	f.rec.on("team create", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_1"}`})
	iv = f.inv(f.terminalEnv(), "", append(args, "--force")...)
	iv.Deps.Getwd = func() (string, error) { return top, nil }
	if err := Team(iv); err != nil {
		t.Fatalf("--force must replace the file: %v", err)
	}
}

// TestTeamCreateForceCarriesSync is card 32's --force round trip
// (folder-sync plan §4.1): --force ALWAYS replaces the file, as it did
// before card 32. The replacement names the new team; a usable `sync`
// member in a file that parses comes across unchanged in meaning; a file
// without one gains none; and a member that cannot be carried is dropped
// with one fixed human line naming a token, never the member's content.
func TestTeamCreateForceCarriesSync(t *testing.T) {
	t.Parallel()
	const oldFile = `{"version":1,"adapter":"supabase","url":"https://old.supabase.co","publishable_key":"sb_publishable_old","team_ref":"t_old","team_name":"old"`
	const marker = "SENTINEL-OLD-FOLDER"
	args := func(f *fixture) []string {
		return []string{"create", "--url", "https://abc.supabase.co", "--key", "sb_publishable_x",
			"--name", "devs", "--secret-file", filepath.Join(f.dirs.Root, "s"), "--force"}
	}
	for name, tc := range map[string]struct {
		doc           string
		worldWritable bool
		want          *teamfile.SyncConfig
		cause         string // the token the not-carried line names; "" means no line
	}{
		"a declared sync member": {
			oldFile + `,"sync":{"folders":["docs/shared",".context/plans"],"later":true},"future":1}`, false,
			&teamfile.SyncConfig{Adapter: "syncthing", Folders: []string{"docs/shared", ".context/plans"}}, "",
		},
		"a named adapter": {
			oldFile + `,"sync":{"adapter":"other","folders":[]}}`, false,
			&teamfile.SyncConfig{Adapter: "other", Folders: []string{}}, "",
		},
		"no sync member stays without one": {oldFile + `}`, false, nil, ""},
		"an unusable member is not carried": {
			oldFile + `,"sync":{"folders":["/` + marker + `"]}}`, false, nil, teamfile.SyncFolderNotRelative,
		},
		// The file itself refuses (a plain-http url): it is replaced all
		// the same, and its member is named as not carried.
		"a refused file that declares sync": {
			strings.Replace(oldFile, "https://old", "http://old", 1) + `,"sync":{"folders":["` + marker + `"]}}`, false,
			nil, teamfile.ReasonURLNotHTTPS,
		},
		// Refused unread, so whether it declared `sync` is unknowable.
		"a file refused unread": {oldFile + `,"sync":{"folders":["` + marker + `"]}}`, true, nil, teamfile.ReasonWorldWritable},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			top := mkCheckout(t, f.dirs.Root)
			path := filepath.Join(top, teamfile.FileName)
			//nolint:gosec // G306: a committed team file IS 0644
			if err := os.WriteFile(path, []byte(tc.doc), 0o644); err != nil {
				t.Fatal(err)
			}
			if tc.worldWritable {
				//nolint:gosec // G302: the world-writable mode is the precondition under test
				if err := os.Chmod(path, 0o646); err != nil {
					t.Fatal(err)
				}
			}
			f.rec.on("profile init", answer{result: `{"ok":true}`})
			f.rec.on("team create", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_1"}`})
			iv := f.inv(f.terminalEnv(), "", args(f)...)
			iv.Deps.Getwd = func() (string, error) { return top, nil }
			if err := Team(iv); err != nil {
				t.Fatalf("--force must always replace the file: %v", err)
			}
			got, err := teamfile.Parse(path)
			if err != nil {
				t.Fatal(err)
			}
			if got.TeamRef != setupTeamRef || got.URL != "https://abc.supabase.co" {
				t.Fatalf("the replacement names %+v, want the new team", got)
			}
			if !reflect.DeepEqual(got.Sync, tc.want) || got.SyncUnusable != "" {
				t.Fatalf("sync = %+v (%q), want %+v", got.Sync, got.SyncUnusable, tc.want)
			}
			// Only `sync` is carried: the replacement is what create writes.
			if len(got.Ignored) != 0 {
				t.Fatalf("the replacement carries unknown members %q", got.Ignored)
			}
			out := f.out.String()
			line := "the previous " + teamfile.FileName + "'s sync member was not carried into the new file (" +
				tc.cause + "); add it again if this project syncs folders\n"
			if tc.cause != "" && !strings.Contains(out, line) {
				t.Fatalf("output lacks the not-carried line %q:\n%s", line, out)
			}
			if tc.cause == "" && strings.Contains(out, "not carried") {
				t.Fatalf("a not-carried line with nothing dropped:\n%s", out)
			}
			if strings.Contains(out, marker) {
				t.Fatalf("the output echoes the old file's content:\n%s", out)
			}
		})
	}
}

// TestTeamCreateForceCarriesPolling is TestTeamCreateForceCarriesSync for
// the `polling` member (card 53): a usable member comes across unchanged
// in meaning — the values it sets, and none it left to the defaults — a
// file without one gains none, and a member that cannot be carried is
// dropped with one fixed human line naming a token.
func TestTeamCreateForceCarriesPolling(t *testing.T) {
	t.Parallel()
	const oldFile = `{"version":1,"adapter":"supabase","url":"https://old.supabase.co","publishable_key":"sb_publishable_old","team_ref":"t_old","team_name":"old"`
	for name, tc := range map[string]struct {
		doc   string
		want  *teamfile.PollingConfig
		cause string // the token the not-carried line names; "" means no line
	}{
		"both values": {
			oldFile + `,"polling":{"heartbeat_seconds":150,"roster_seconds":900,"later":true}}`,
			&teamfile.PollingConfig{HeartbeatSeconds: 150, RosterSeconds: 900}, "",
		},
		"one value stays one value": {
			oldFile + `,"polling":{"roster_seconds":60}}`, &teamfile.PollingConfig{RosterSeconds: 60}, "",
		},
		"no polling member stays without one": {oldFile + `}`, nil, ""},
		"an unusable member is not carried": {
			oldFile + `,"polling":{"heartbeat_seconds":5}}`, nil, teamfile.PollingHeartbeatOutOfRange,
		},
		// Card 61: an idle close of 0 is off, a value, and comes across as
		// 0 — not as the member left out, which would be the default.
		"an idle close of zero stays zero": {
			oldFile + `,"polling":{"idle_close_hours":0}}`, &teamfile.PollingConfig{IdleCloseHours: new(int)}, "",
		},
		"an idle close beside a timer": {
			oldFile + `,"polling":{"heartbeat_seconds":60,"idle_close_hours":24}}`,
			&teamfile.PollingConfig{HeartbeatSeconds: 60, IdleCloseHours: func(n int) *int { return &n }(24)}, "",
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			top := mkCheckout(t, f.dirs.Root)
			path := filepath.Join(top, teamfile.FileName)
			//nolint:gosec // G306: a committed team file IS 0644
			if err := os.WriteFile(path, []byte(tc.doc), 0o644); err != nil {
				t.Fatal(err)
			}
			f.rec.on("profile init", answer{result: `{"ok":true}`})
			f.rec.on("team create", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_1"}`})
			iv := f.inv(f.terminalEnv(), "", "create", "--url", "https://abc.supabase.co", "--key", "sb_publishable_x",
				"--name", "devs", "--secret-file", filepath.Join(f.dirs.Root, "s"), "--force")
			iv.Deps.Getwd = func() (string, error) { return top, nil }
			if err := Team(iv); err != nil {
				t.Fatalf("--force must always replace the file: %v", err)
			}
			got, err := teamfile.Parse(path)
			if err != nil {
				t.Fatal(err)
			}
			if !reflect.DeepEqual(got.Polling, tc.want) || got.PollingUnusable != "" {
				t.Fatalf("polling = %+v (%q), want %+v", got.Polling, got.PollingUnusable, tc.want)
			}
			if len(got.Ignored) != 0 {
				t.Fatalf("the replacement carries unknown members %q", got.Ignored)
			}
			out := f.out.String()
			line := "the previous " + teamfile.FileName + "'s polling member was not carried into the new file (" +
				tc.cause + "); add it again if this team tunes its intervals\n"
			if tc.cause != "" && !strings.Contains(out, line) {
				t.Fatalf("output lacks the not-carried line %q:\n%s", line, out)
			}
			if tc.cause == "" && strings.Contains(out, "not carried") {
				t.Fatalf("a not-carried line with nothing dropped:\n%s", out)
			}
		})
	}
}

// joinFixture prepares a checkout with a team file and the join answers.
func joinFixture(t *testing.T) (*fixture, string) {
	t.Helper()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeCheckoutFile(t, top)
	f.rec.on("team join", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_2","rejoined":false}`})
	return f, top
}

// joinInv builds the TTY join invocation with recording seams.
func joinInv(f *fixture, top, secret string, confirmAnswer bool, prompts *[]string) Invocation {
	iv := f.inv(f.terminalEnv(), "", "join")
	iv.Deps.Getwd = func() (string, error) { return top, nil }
	iv.Deps.IsTerminal = func(io.Reader) bool { return true }
	iv.Deps.ReadSecret = func() (string, error) { return secret, nil }
	iv.Deps.Confirm = func(prompt string) (bool, error) {
		if prompts != nil {
			*prompts = append(*prompts, prompt)
		}
		return confirmAnswer, nil
	}
	return iv
}

func TestTeamJoinFirstJoin(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	var prompts []string
	if err := Team(joinInv(f, top, setupSecret, true, &prompts)); err != nil {
		t.Fatal(err)
	}
	// The gate showed name, ref and host from the file, before the secret.
	if len(prompts) != 1 || !strings.Contains(prompts[0], `"devs"`) ||
		!strings.Contains(prompts[0], setupTeamRef) || !strings.Contains(prompts[0], "abc.supabase.co") {
		t.Fatalf("confirm gate = %q", prompts)
	}
	// Binding patched and pin written.
	key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	if _, err := teamstore.LoadBinding(f.dirs.BrigadeConfig, key); err != nil {
		t.Fatalf("binding after join: %v", err)
	}
	canon, _ := teamfile.Canonicalize(top)
	if _, ok, _ := teamstore.LookupPin(f.dirs.BrigadeConfig, canon); !ok {
		t.Fatal("no pin after join")
	}
	// The bundled adapter is NOT named in the gate.
	if strings.Contains(prompts[0], "via adapter") {
		t.Fatalf("the bundled adapter must not be named: %q", prompts[0])
	}
}

func TestTeamJoinDeclinedWritesNothing(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	before := storeHash(t, f.dirs.BrigadeConfig)
	spawns := f.rec.count()
	wantCode(t, Team(joinInv(f, top, setupSecret, false, nil)), protocol.CodeUsage, "")
	if storeHash(t, f.dirs.BrigadeConfig) != before {
		t.Fatal("a declined gate wrote to the store")
	}
	if f.rec.count() != spawns {
		t.Fatal("a declined gate spawned an adapter")
	}
}

// TestTeamJoinWaitsForAFollowThatHoldsTheLock: a session's hook can be
// following this team's move while the member joins it themselves (work
// item 327). A follow joins under a lock, having read under it that the
// machine is no member yet; a join sent beside it, before either has a
// credential, leaves the backend two memberships of one machine. So the
// member's join takes the same lock, once the person has answered: while
// another process holds it nothing is sent, and the join goes through when
// it is free.
func TestTeamJoinWaitsForAFollowThatHoldsTheLock(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	if err := os.MkdirAll(f.dirs.BrigadeConfig, 0o700); err != nil {
		t.Fatal(err)
	}
	iv := joinInv(f, top, setupSecret, true, nil)
	// A follow takes the lock while the member types the secret, and holds
	// it for a while. What the adapter had been sent when it let go is what
	// the join sent beside it.
	sent := make(chan []string, 1)
	iv.Deps.ReadSecret = func() (string, error) {
		lock, err := adapterkit.LockFile(filepath.Join(f.dirs.BrigadeConfig, "team-move.lock"), time.Second)
		if err != nil {
			return "", err
		}
		go func() {
			time.Sleep(300 * time.Millisecond)
			sent <- f.rec.verbs()
			_ = lock.Unlock()
		}()
		return setupSecret, nil
	}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if held := <-sent; slices.Contains(held, "team join") {
		t.Fatalf("the join was sent while another process held the follow's lock: %v", held)
	}
	if n := countOf(f.rec.verbs(), "team join"); n != 1 {
		t.Fatalf("%d joins were sent once the lock was free, want 1", n)
	}
	canon, _ := teamfile.Canonicalize(top)
	if _, ok, _ := teamstore.LookupPin(f.dirs.BrigadeConfig, canon); !ok {
		t.Fatal("no pin after the join")
	}
}

// TestTeamJoinGoesOnWithoutALockItCannotHave: the lock is one for the whole
// store, and a follow holds it while it asks an old backend that may be slow
// or gone, a new one each minute for each checkout. A join is the member's
// own command and is never refused for that (work item 327). It waits for
// the lock as long as it may; when a follow still holds it then, or when
// the lock cannot be had at all, the join is sent without it, and the
// binding and the pin are written as by any join. The follow that held the
// lock reads the membership again before its own join
// (TestAFollowSeesTheJoinThatWentAheadWhileItsBackendHung, in teammove).
func TestTeamJoinGoesOnWithoutALockItCannotHave(t *testing.T) {
	t.Parallel()
	joined := func(t *testing.T, f *fixture, top string) {
		t.Helper()
		sent := slices.DeleteFunc(f.rec.verbs(), func(verb string) bool { return verb != "team join" })
		if len(sent) != 1 {
			t.Fatalf("%d joins were sent, want 1", len(sent))
		}
		key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
		if _, err := teamstore.LoadBinding(f.dirs.BrigadeConfig, key); err != nil {
			t.Fatalf("the binding after the join: %v", err)
		}
		canon, _ := teamfile.Canonicalize(top)
		if _, ok, _ := teamstore.LookupPin(f.dirs.BrigadeConfig, canon); !ok || !strings.Contains(f.out.String(), `joined team "devs"`) {
			t.Fatalf("the pin, or the join's line: %q", f.out.String())
		}
	}

	t.Run("a follow holds the lock for longer than the join waits", func(t *testing.T) {
		t.Parallel()
		f, top := joinFixture(t)
		if err := os.MkdirAll(f.dirs.BrigadeConfig, 0o700); err != nil {
			t.Fatal(err)
		}
		lock, err := adapterkit.LockFile(filepath.Join(f.dirs.BrigadeConfig, "team-move.lock"), time.Second)
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _ = lock.Unlock() })
		iv := joinInv(f, top, setupSecret, true, nil)
		const wait = 150 * time.Millisecond
		iv.Deps.FollowLockWait = wait
		began := time.Now()
		if err := Team(iv); err != nil {
			t.Fatalf("a join beside a follow that holds the lock: %v", err)
		}
		// It waited for the follow before it went on.
		if waited := time.Since(began); waited < wait {
			t.Fatalf("the join went on after %v, before its wait of %v was over", waited, wait)
		}
		joined(t, f, top)
		if !strings.Contains(f.errb.String(), "the join goes on without it") {
			t.Fatalf("the join said nothing of the lock it did not have: %q", f.errb.String())
		}
	})

	t.Run("the lock cannot be had at all", func(t *testing.T) {
		t.Parallel()
		f, top := joinFixture(t)
		// A directory where the lock's file goes: no lock can be taken on it.
		if err := os.MkdirAll(filepath.Join(f.dirs.BrigadeConfig, "team-move.lock"), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := Team(joinInv(f, top, setupSecret, true, nil)); err != nil {
			t.Fatalf("a join whose lock cannot be had: %v", err)
		}
		joined(t, f, top)
	})
}

// TestTeamJoinFindsTheMembershipAFollowMade: the follow finished while the
// member was at the join's question: under the lock the store now holds a
// membership of the file's team that was not there when the join began. The
// machine is a member the file describes, so the join presents no secret
// for a second membership: it writes the checkout's pin and says so.
func TestTeamJoinFindsTheMembershipAFollowMade(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	iv := joinInv(f, top, setupSecret, true, nil)
	iv.Deps.Confirm = func(string) (bool, error) {
		// What a follow's join leaves: the binding of the team on the backend
		// the file names.
		tf, err := teamfile.Parse(filepath.Join(top, teamfile.FileName))
		if err != nil {
			return false, err
		}
		return true, write.EnsureBinding(f.dirs.BrigadeConfig, key, tf.Adapter, tf.URL, tf.PublishableKey, tf.Certificate, tf.TeamRef, tf.TeamName, "p_followed")
	}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if n := countOf(f.rec.verbs(), "team join"); n != 0 {
		t.Fatalf("%d joins were sent for a machine that a follow had joined, want none", n)
	}
	if binding, err := teamstore.LoadBinding(f.dirs.BrigadeConfig, key); err != nil || binding.PrincipalRef != "p_followed" {
		t.Fatalf("the membership after the join: %+v, %v", binding, err)
	}
	canon, _ := teamfile.Canonicalize(top)
	if _, ok, _ := teamstore.LookupPin(f.dirs.BrigadeConfig, canon); !ok || !strings.Contains(f.out.String(), `joined team "devs"`) {
		t.Fatalf("the pin, or the join's line: %q", f.out.String())
	}
}

// TestTeamJoinPresentsItsSecretBesideAMembershipTheFileDoesNotDescribe: the
// membership that appeared while the member was asked spares the join only
// when it is one the team file describes, member by member. One that names
// the file's team under another key (or, on a Brigade server, another
// certificate) is of a file that has changed since: a pin written beside it
// would be a pin no session's start accepts. The join is sent with the
// secret, as it would have been, and the binding is the file's afterwards.
func TestTeamJoinPresentsItsSecretBesideAMembershipTheFileDoesNotDescribe(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	tf, err := teamfile.Parse(filepath.Join(top, teamfile.FileName))
	if err != nil {
		t.Fatal(err)
	}
	iv := joinInv(f, top, setupSecret, true, nil)
	iv.Deps.Confirm = func(string) (bool, error) {
		return true, write.EnsureBinding(f.dirs.BrigadeConfig, key, tf.Adapter, tf.URL, "sb_publishable_of_an_earlier_file", tf.Certificate, tf.TeamRef, tf.TeamName, "p_followed")
	}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if n := countOf(f.rec.verbs(), "team join"); n != 1 {
		t.Fatalf("%d joins were sent beside a membership the file does not describe, want 1", n)
	}
	binding, err := teamstore.LoadBinding(f.dirs.BrigadeConfig, key)
	if err != nil || teamstore.VerifyBinding(binding, tf) != nil {
		t.Fatalf("the membership after the join is not the one the file describes: %+v, %v", binding, err)
	}
}

// countOf is how often verb is among verbs.
func countOf(verbs []string, verb string) int {
	n := 0
	for _, v := range verbs {
		if v == verb {
			n++
		}
	}
	return n
}

func TestTeamJoinWrongTeamSecretRefusedLocally(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	spawns := f.rec.count()
	err := Team(joinInv(f, top, "brg1.t_other.join-secret-value-999", true, nil))
	wantCode(t, err, protocol.CodeInvalidInput, "")
	if f.rec.count() != spawns {
		t.Fatal("a wrong-team secret must refuse locally with zero spawns")
	}
}

func TestTeamJoinNonTTYNeverOpensTheFile(t *testing.T) {
	t.Parallel()
	// A file that would REFUSE if parsed AND cannot be read at all: the
	// stdin join (the scripted path, correction 7) must succeed through
	// the real pass-through regardless, which proves the non-TTY path
	// never opens the repo file.
	f, dump := passThroughFixture(t, fakeadapter.Script{
		Responses: map[string][]fakeadapter.Response{
			"team join": {{Result: []byte(`{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_2","rejoined":false}`)}},
		},
	})
	top := mkCheckout(t, f.dirs.Root)
	path := filepath.Join(top, teamfile.FileName)
	if err := os.WriteFile(path, []byte(`{"unknown_field":true}`), 0o000); err != nil {
		t.Fatal(err)
	}
	doc := `{"join_secret":"` + setupSecret + `"}`
	iv := f.inv(f.terminalEnv(), doc, "join", "--team", "t_bob")
	iv.Deps.Getwd = func() (string, error) { return top, nil }
	iv.Deps.IsTerminal = func(io.Reader) bool { return false }
	iv.Deps.Spawn = nil // the real fake adapter, across the process boundary
	if err := Team(iv); err != nil {
		t.Fatalf("the stdin join must not consult the poisoned file: %v", err)
	}
	if invs := readDump(t, dump); len(invs) != 1 || invs[0].Verb != "join" {
		t.Fatalf("dump = %+v, want exactly the one join", invs)
	}
}

func TestTeamJoinCrossTeamRepointDemandsTheSecret(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	// The checkout was consented to team A; a PR re-points the file to
	// team B, which this user ALSO has a credential for.
	canon, _ := teamfile.Canonicalize(top)
	if err := write.Pin(f.dirs.BrigadeConfig, canon, teamstore.Pin{
		Adapter: "supabase", URL: "https://abc.supabase.co",
		PublishableKey: "sb_publishable_x", TeamRef: "t_A",
	}); err != nil {
		t.Fatal(err)
	}
	keyB := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	if err := adapterkit.SaveProfile(f.dirs.BrigadeConfig, keyB, &adapterkit.Profile{
		Version: adapterkit.ProfileVersion, Adapter: "supabase",
		URL: "https://abc.supabase.co", PublishableKey: "sb_publishable_x",
		TeamRef: setupTeamRef,
	}); err != nil {
		t.Fatal(err)
	}
	writeCheckoutFile(t, top)
	f.rec.on("session list", answer{result: `{"sessions":[],"server_time":"2026-09-06T18:00:00Z"}`})
	f.rec.on("team join", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_2","rejoined":true}`})

	secretAsked := false
	iv := joinInv(f, top, setupSecret, true, nil)
	iv.Deps.ReadSecret = func() (string, error) { secretAsked = true; return setupSecret, nil }
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if !secretAsked {
		t.Fatal("a cross-team re-point MUST demand the join secret (the high fix)")
	}
	pin, ok, _ := teamstore.LookupPin(f.dirs.BrigadeConfig, canon)
	if !ok || pin.TeamRef != setupTeamRef {
		t.Fatalf("pin after re-point = %+v", pin)
	}
}

func TestTeamJoinKeyOnlyDriftNeedsNoSecret(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	canon, _ := teamfile.Canonicalize(top)
	// Same team, rotated publishable key in the file.
	if err := write.Pin(f.dirs.BrigadeConfig, canon, teamstore.Pin{
		Adapter: "supabase", URL: "https://abc.supabase.co",
		PublishableKey: "sb_publishable_OLD", TeamRef: setupTeamRef,
	}); err != nil {
		t.Fatal(err)
	}
	key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	if err := adapterkit.SaveProfile(f.dirs.BrigadeConfig, key, &adapterkit.Profile{
		Version: adapterkit.ProfileVersion, Adapter: "supabase",
		URL: "https://abc.supabase.co", PublishableKey: "sb_publishable_OLD",
		TeamRef: setupTeamRef, PrincipalRef: "p_keep",
	}); err != nil {
		t.Fatal(err)
	}
	writeCheckoutFile(t, top)
	f.rec.on("session list", answer{result: `{"sessions":[],"server_time":"2026-09-06T18:00:00Z"}`})
	f.rec.on("profile init", answer{result: `{"ok":true}`})

	iv := joinInv(f, top, "", true, nil)
	iv.Deps.ReadSecret = func() (string, error) {
		t.Fatal("a key-only drift must not ask for the secret")
		return "", nil
	}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	// Correction 1: pin AND binding both carry the new key; the
	// principal is untouched.
	pin, ok, _ := teamstore.LookupPin(f.dirs.BrigadeConfig, canon)
	if !ok || pin.PublishableKey != "sb_publishable_x" {
		t.Fatalf("pin after rotation = %+v", pin)
	}
	b, err := teamstore.LoadBinding(f.dirs.BrigadeConfig, key)
	if err != nil || b.PublishableKey != "sb_publishable_x" || b.PrincipalRef != "p_keep" {
		t.Fatalf("binding after rotation = %+v, %v", b, err)
	}
	// The supabase dialect drove profile init (the rotation rewrite)
	// and never team join.
	joined := false
	for _, v := range f.rec.verbs() {
		if v == "team join" {
			joined = true
		}
	}
	if joined {
		t.Fatal("a key-only drift must not re-join")
	}
}

func TestResolveTeamKeyPrecedence(t *testing.T) { //nolint:tparallel // the subtests build the store stepwise, in order
	f := newFixture(t)
	cfg := f.dirs.BrigadeConfig
	save := func(key, ref, name string) {
		t.Helper()
		if err := adapterkit.SaveProfile(cfg, key, &adapterkit.Profile{
			Version: adapterkit.ProfileVersion, Adapter: "supabase",
			URL: "https://abc.supabase.co", PublishableKey: "k",
			TeamRef: ref, TeamName: name,
		}); err != nil {
			t.Fatal(err)
		}
	}
	keyA := teamstore.Key("supabase", "https://abc.supabase.co", "t_A")
	outside := filepath.Join(f.dirs.Root, "elsewhere")
	//nolint:gosec // G301: an ordinary directory
	if err := os.MkdirAll(outside, 0o755); err != nil {
		t.Fatal(err)
	}

	t.Run("empty store answers the legacy default", func(t *testing.T) {
		got, err := resolveTeamKeyIn(cfg, "", outside)
		if err != nil || got != adapterkit.DefaultProfileName {
			t.Fatalf("= %q, %v", got, err)
		}
	})

	save(keyA, "t_A", "alpha")
	t.Run("a sole team is the fallback", func(t *testing.T) {
		got, err := resolveTeamKeyIn(cfg, "", outside)
		if err != nil || got != keyA {
			t.Fatalf("= %q, %v", got, err)
		}
	})

	keyB := teamstore.Key("supabase", "https://abc.supabase.co", "t_B")
	save(keyB, "t_B", "beta")
	t.Run("an ambiguous store refuses, never guesses", func(t *testing.T) {
		_, err := resolveTeamKeyIn(cfg, "", outside)
		var pe *protocol.Error
		if !errors.As(err, &pe) || pe.Details["reason"] != "team_ambiguous" {
			t.Fatalf("two teams, no pin, no --team: %v", err)
		}
	})
	t.Run("--team by ref beats the ambiguity", func(t *testing.T) {
		got, err := resolveTeamKeyIn(cfg, "t_B", outside)
		if err != nil || got != keyB {
			t.Fatalf("= %q, %v", got, err)
		}
	})
	t.Run("--team by name works and an unknown one refuses", func(t *testing.T) {
		if got, err := resolveTeamKeyIn(cfg, "alpha", outside); err != nil || got != keyA {
			t.Fatalf("= %q, %v", got, err)
		}
		_, err := resolveTeamKeyIn(cfg, "nosuch", outside)
		var pe *protocol.Error
		if !errors.As(err, &pe) || pe.Details["reason"] != "team_unknown" {
			t.Fatalf("unknown --team: %v", err)
		}
	})

	top := mkCheckout(t, f.dirs.Root)
	canon, _ := teamfile.Canonicalize(top)
	if err := write.Pin(cfg, canon, teamstore.Pin{
		Adapter: "supabase", URL: "https://abc.supabase.co",
		PublishableKey: "k", TeamRef: "t_B",
	}); err != nil {
		t.Fatal(err)
	}
	t.Run("the pin governs in a checkout", func(t *testing.T) {
		got, err := resolveTeamKeyIn(cfg, "", top)
		if err != nil || got != keyB {
			t.Fatalf("= %q, %v", got, err)
		}
	})
	t.Run("--team beats the pin", func(t *testing.T) {
		got, err := resolveTeamKeyIn(cfg, "t_A", top)
		if err != nil || got != keyA {
			t.Fatalf("= %q, %v", got, err)
		}
	})
}

func TestTeamListRendersTheStore(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	if err := adapterkit.SaveProfile(f.dirs.BrigadeConfig, key, &adapterkit.Profile{
		Version: adapterkit.ProfileVersion, Adapter: "supabase",
		URL: "https://abc.supabase.co", PublishableKey: "k",
		TeamRef: setupTeamRef, TeamName: "devs", PrincipalRef: "p_1",
	}); err != nil {
		t.Fatal(err)
	}
	iv := f.inv(f.terminalEnv(), "", "list")
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	out := f.out.String()
	for _, want := range []string{"devs", setupTeamRef, "abc.supabase.co", "key=" + key} {
		if !strings.Contains(out, want) {
			t.Fatalf("team list output %q lacks %q", out, want)
		}
	}
}

// --- the default label (card 24, part B) ---------------------------------

// accountEmail is the address the fixtures default to.
const accountEmail = "alice@example.com"

// writeAccountFile puts a Claude Code config naming accountEmail in dir,
// as a signed-in install has one.
func writeAccountFile(t *testing.T, dir string) {
	t.Helper()
	doc := `{"numStartups":7,"oauthAccount":{"accountUuid":"u-1","emailAddress":"` + accountEmail + `"}}`
	if err := os.WriteFile(filepath.Join(dir, account.FileName), []byte(doc), 0o600); err != nil {
		t.Fatal(err)
	}
}

// sentLabel reads the human_label off the request the named verb carried.
// The verb is looked up rather than indexed: how many spawns precede it
// (describe, profile init) is not what these tests are about.
func sentLabel(t *testing.T, f *fixture, verb string) string {
	t.Helper()
	verbs := f.rec.verbs()
	i := slices.Index(verbs, verb)
	if i < 0 {
		t.Fatalf("%q was never spawned (verbs %q)", verb, verbs)
	}
	var req struct {
		HumanLabel string `json:"human_label"`
	}
	if err := json.Unmarshal(f.rec.spec(t, i).Stdin, &req); err != nil {
		t.Fatalf("%s request: %v", verb, err)
	}
	return req.HumanLabel
}

// createInv is a non-interactive `team create` at a terminal: --name is
// given, so nothing prompts.
func createInv(t *testing.T, f *fixture, top string, extra ...string) Invocation {
	t.Helper()
	args := append([]string{"create", "--url", "https://abc.supabase.co", "--key", "sb_publishable_x",
		"--name", "devs", "--secret-file", filepath.Join(f.dirs.Root, "team.secret")}, extra...)
	f.rec.on("profile init", answer{result: `{"profile":"x","initialized":true}`})
	f.rec.on("team create", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_1"}`})
	iv := f.inv(f.terminalEnv(), "", args...)
	iv.Deps.Getwd = func() (string, error) { return top, nil }
	return iv
}

func TestTeamCreateDefaultsTheLabelToTheAccountEmail(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeAccountFile(t, f.dirs.Home)

	if err := Team(createInv(t, f, top)); err != nil {
		t.Fatal(err)
	}
	if got := sentLabel(t, f, "team create"); got != accountEmail {
		t.Fatalf("team create sent human_label %q, want %q", got, accountEmail)
	}
}

func TestTeamCreateLabelFlagBeatsTheDefault(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeAccountFile(t, f.dirs.Home)

	if err := Team(createInv(t, f, top, "--label", "Alice of Ops")); err != nil {
		t.Fatal(err)
	}
	if got := sentLabel(t, f, "team create"); got != "Alice of Ops" {
		t.Fatalf("team create sent human_label %q, want the flag's value", got)
	}
}

func TestTeamCreateSendsNoLabelWhenOptedOut(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeAccountFile(t, f.dirs.Home)

	iv := createInv(t, f, top)
	iv.Environ = f.terminalEnv("BRIGADE_LABEL=none")
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if got := sentLabel(t, f, "team create"); got != "" {
		t.Fatalf("team create sent human_label %q for a member who opted out", got)
	}
}

// With no account to read the request carries no label — the shape every
// member had before this version.
func TestTeamCreateSendsNoLabelWithoutAnAccount(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)

	if err := Team(createInv(t, f, top)); err != nil {
		t.Fatal(err)
	}
	if got := sentLabel(t, f, "team create"); got != "" {
		t.Fatalf("team create sent human_label %q with no account file to read", got)
	}
}

// At the terminal the default is shown in the prompt's brackets before it
// is sent: that is where the member consents to sharing their address, and
// typing a label there still overrides it.
func TestTeamCreatePromptOffersTheAccountEmail(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeAccountFile(t, f.dirs.Home)
	f.rec.on("profile init", answer{result: `{"profile":"x","initialized":true}`})
	f.rec.on("team create", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_1"}`})

	var prompts []string
	answers := []string{"devs", ""}
	iv := f.inv(f.terminalEnv(), "", "create", "--url", "https://abc.supabase.co",
		"--key", "sb_publishable_x", "--secret-file", filepath.Join(f.dirs.Root, "team.secret"))
	iv.Deps.Getwd = func() (string, error) { return top, nil }
	iv.Deps.IsTerminal = func(io.Reader) bool { return true }
	iv.Deps.PromptLine = func(p string) (string, error) {
		prompts = append(prompts, p)
		out := answers[0]
		answers = answers[1:]
		return out, nil
	}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if len(prompts) != 2 || !strings.Contains(prompts[1], "["+accountEmail+"]") {
		t.Fatalf("prompts = %q, want the second to offer %q", prompts, accountEmail)
	}
	if got := sentLabel(t, f, "team create"); got != accountEmail {
		t.Fatalf("an empty answer sent %q, want the offered default", got)
	}
}

// The prompt above fires on one path only — a terminal create that also
// omitted --name. The documented invocation passes --name (and an
// in-session one must), so the report is what tells the administrator
// which address went to the backend. It is the roster's own member
// column, so it reads as their teammates will see them.
func TestTeamCreateReportsTheLabelItSent(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeAccountFile(t, f.dirs.Home)

	iv := createInv(t, f, top)
	iv.Deps.PromptLine = func(string) (string, error) {
		t.Fatal("team create --name prompted for something")
		return "", nil
	}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	want := "sent your display label: " + accountEmail + " [p_1]"
	if out := f.out.String(); !strings.Contains(out, want) {
		t.Fatalf("output %q lacks %q", out, want)
	}
}

// Opted out, the line still appears and says what was sent — nothing. A
// silently absent line would read as "no disclosure", which is the one
// thing this report must never be.
func TestTeamCreateReportsThatItSentNoLabel(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeAccountFile(t, f.dirs.Home)

	iv := createInv(t, f, top)
	iv.Environ = f.terminalEnv("BRIGADE_LABEL=none")
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	out := f.out.String()
	if !strings.Contains(out, "sent no display label") {
		t.Fatalf("output %q lacks the no-label line", out)
	}
	if strings.Contains(out, accountEmail) {
		t.Fatalf("output %q names the account email of a member who opted out", out)
	}
}

func TestTeamJoinDefaultsTheLabelToTheAccountEmail(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	writeAccountFile(t, f.dirs.Home)

	if err := Team(joinInv(f, top, setupSecret, true, nil)); err != nil {
		t.Fatal(err)
	}
	if got := sentLabel(t, f, "team join"); got != accountEmail {
		t.Fatalf("team join sent human_label %q, want %q", got, accountEmail)
	}
}

func TestTeamJoinLabelFlagBeatsTheDefault(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	writeAccountFile(t, f.dirs.Home)

	iv := joinInv(f, top, setupSecret, true, nil)
	iv.Args = []string{"join", "--label", "Alice of Ops"}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if got := sentLabel(t, f, "team join"); got != "Alice of Ops" {
		t.Fatalf("team join sent human_label %q, want the flag's value", got)
	}
}

func TestTeamJoinSendsNoLabelWhenOptedOut(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	writeAccountFile(t, f.dirs.Home)

	iv := joinInv(f, top, setupSecret, true, nil)
	iv.Environ = f.terminalEnv("BRIGADE_LABEL=none")
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if got := sentLabel(t, f, "team join"); got != "" {
		t.Fatalf("team join sent human_label %q for a member who opted out", got)
	}
}

// A literal option is the label, and it is sanitised: the option comes
// from the user's own settings, but nothing reaches the wire unsanitised.
func TestTeamJoinLiteralLabelOption(t *testing.T) {
	t.Parallel()
	f, top := joinFixture(t)
	writeAccountFile(t, f.dirs.Home)

	iv := joinInv(f, top, setupSecret, true, nil)
	iv.Environ = f.terminalEnv("BRIGADE_LABEL=Alice of Ops")
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if got := sentLabel(t, f, "team join"); got != "Alice of Ops" {
		t.Fatalf("team join sent human_label %q, want the option's literal", got)
	}
}

// memberFixture is a checkout that is joined: pinned to the fixture's
// team, on a machine whose membership was joined with the label given
// (work item 326). The backend answers a join as a rejoin of that member.
func memberFixture(t *testing.T, label string) (*fixture, string) {
	t.Helper()
	f := newFixture(t)
	top := mkCheckout(t, f.dirs.Root)
	writeCheckoutFile(t, top)
	canon, _ := teamfile.Canonicalize(top)
	if err := write.Pin(f.dirs.BrigadeConfig, canon, teamstore.Pin{
		Adapter: "supabase", URL: "https://abc.supabase.co", PublishableKey: "sb_publishable_x", TeamRef: setupTeamRef,
	}); err != nil {
		t.Fatal(err)
	}
	key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	if err := adapterkit.SaveProfile(f.dirs.BrigadeConfig, key, &adapterkit.Profile{
		Version: adapterkit.ProfileVersion, Adapter: "supabase",
		URL: "https://abc.supabase.co", PublishableKey: "sb_publishable_x",
		TeamRef: setupTeamRef, TeamName: "devs", PrincipalRef: "p_keep", HumanLabel: label,
	}); err != nil {
		t.Fatal(err)
	}
	f.rec.on("team join", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_keep","rejoined":true}`})
	f.rec.on("session list", answer{result: `{"sessions":[],"server_time":"2026-12-28T12:00:00Z"}`})
	return f, top
}

// A member corrects the label a team holds for them with the join's own
// flag: the join is sent again with the secret and the label, and the
// checkout's consent is not asked for a second time (work item 326).
func TestTeamJoinWithALabelCorrectsTheLabelOfAMember(t *testing.T) {
	t.Parallel()
	f, top := memberFixture(t, "wrong@example.com")
	var prompts []string
	iv := joinInv(f, top, setupSecret, true, &prompts)
	iv.Args = []string{"join", "--label", "Alice of Ops"}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if verbs := f.rec.verbs(); !slices.Equal(verbs, []string{"session list", "team join"}) {
		t.Fatalf("spawned %q, want the question and the one join", verbs)
	}
	if got := sentLabel(t, f, "team join"); got != "Alice of Ops" {
		t.Errorf("the join sent human_label %q", got)
	}
	var req struct {
		JoinSecret string `json:"join_secret"`
	}
	if err := json.Unmarshal(f.rec.spec(t, 1).Stdin, &req); err != nil || req.JoinSecret != setupSecret {
		t.Errorf("the join sent the secret %q (%v)", req.JoinSecret, err)
	}
	if len(prompts) != 0 {
		t.Errorf("a checkout that is joined was asked to consent again: %q", prompts)
	}
	want := "label: team \"devs\" holds \"Alice of Ops\" for this machine's membership now; this machine had joined with \"wrong@example.com\"\n"
	if out := f.out.String(); !strings.HasPrefix(out, want) {
		t.Errorf("stdout = %q, want it to begin %q", out, want)
	}
	key := teamstore.Key("supabase", "https://abc.supabase.co", setupTeamRef)
	if o, err := teamstore.LoadLabelOrigin(f.dirs.BrigadeConfig, key); err != nil || o.Source != teamstore.LabelFromFlag || !o.Describes("Alice of Ops") {
		t.Errorf("the label's record = %+v, %v; want it to say the flag sent this label", o, err)
	}
}

// Without the flag no join is sent, whatever the label option resolves to.
// With the label the machine joined with, none is sent either. In both the
// secret is not asked for: the backend is asked once whether it still holds
// the membership, and it does.
func TestTeamJoinOfAMemberSendsNothingWithoutANewLabel(t *testing.T) {
	t.Parallel()
	for _, args := range [][]string{{"join"}, {"join", "--label", "same@example.com"}} {
		f, top := memberFixture(t, "same@example.com")
		writeAccountFile(t, f.dirs.Home)
		iv := joinInv(f, top, setupSecret, true, nil)
		iv.Args = args
		iv.Deps.ReadSecret = func() (string, error) {
			t.Errorf("%q asked for the secret", args)
			return "", nil
		}
		if err := Team(iv); err != nil {
			t.Fatal(err)
		}
		want := "already joined: this checkout is pinned to team \"devs\" (" + setupTeamRef + ")\n"
		if len(args) > 1 {
			want = "unchanged: this machine joined team \"devs\" with the label \"same@example.com\" already\n"
		}
		if !slices.Equal(f.rec.verbs(), []string{"session list"}) || f.out.String() != want {
			t.Errorf("%q: spawned %q, stdout %q, want %q", args, f.rec.verbs(), f.out.String(), want)
		}
	}
}

// A secret of another team is refused before a join is sent, as on a
// first join.
func TestTeamJoinWithALabelRefusesAnotherTeamsSecret(t *testing.T) {
	t.Parallel()
	f, top := memberFixture(t, "wrong@example.com")
	iv := joinInv(f, top, "brg1.t_other.join-secret-value-123", true, nil)
	iv.Args = []string{"join", "--label", "Alice of Ops"}
	perr := wantCodeErr(t, Team(iv), protocol.CodeInvalidInput, "")
	if perr.Details["reason"] != "secret_team_mismatch" || slices.Contains(f.rec.verbs(), "team join") {
		t.Fatalf("refusal %+v, spawned %q", perr, f.rec.verbs())
	}
}

// A backend that answers another principal did not hold the membership:
// the line says a member was made, never that a label was changed.
func TestTeamJoinWithALabelSaysWhenTheBackendMadeAMember(t *testing.T) {
	t.Parallel()
	f, top := memberFixture(t, "wrong@example.com")
	f.rec.on("team join", answer{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_another","rejoined":false}`})
	iv := joinInv(f, top, setupSecret, true, nil)
	iv.Args = []string{"join", "--label", "Alice of Ops"}
	if err := Team(iv); err != nil {
		t.Fatal(err)
	}
	if out := f.out.String(); !strings.HasPrefix(out, "joined team \"devs\" as a new member [p_anothe] with the label \"Alice of Ops\"") || strings.Contains(out, "label: team") {
		t.Fatalf("stdout = %q", out)
	}
}

// Whoever joined with a leaked secret is put out when it is replaced, and
// comes back by the join they are sent the new one for, with the label they
// had or without one (work item 721): this machine's files still say
// joined, so the backend is asked, and the join goes out as a first one
// does, under the label the machine had joined with.
func TestTeamJoinBringsBackAMemberWhoWasPutOut(t *testing.T) {
	t.Parallel()
	for _, code := range []protocol.Code{protocol.CodeUnauthorized, protocol.CodeUnauthenticated} {
		for _, args := range [][]string{{"join"}, {"join", "--label", "same@example.com"}, {"join", "--label", "Alice of Ops"}} {
			f, top := memberFixture(t, "same@example.com")
			f.rec.answers["session list"] = []answer{{errObj: &protocol.ErrorObject{Code: code, Message: "not an active member of this team"}}}
			writeAccountFile(t, f.dirs.Home)
			var prompts []string
			iv := joinInv(f, top, setupSecret, true, &prompts)
			iv.Args = args
			if err := Team(iv); err != nil {
				t.Fatalf("%s %q: %v", code, args, err)
			}
			if verbs := f.rec.verbs(); !slices.Equal(verbs, []string{"session list", "team join"}) {
				t.Fatalf("%s %q: spawned %q", code, args, verbs)
			}
			want := "same@example.com"
			if len(args) > 1 {
				want = args[2]
			}
			if got := sentLabel(t, f, "team join"); got != want {
				t.Errorf("%s %q: the join sent the label %q, want %q", code, args, got, want)
			}
			if len(prompts) != 1 || !strings.HasPrefix(prompts[0], "rejoin team \"devs\"") {
				t.Errorf("%s %q: asked %q", code, args, prompts)
			}
			out, first := f.out.String(), "the backend no longer accepts this machine's membership of team \"devs\""
			if code == protocol.CodeUnauthenticated {
				first = "this machine has no credential that the backend accepts for team \"devs\""
			}
			if out != first+"; joining it again takes the team's current join secret\nrejoined team \"devs\" ("+setupTeamRef+"); sessions in this checkout attach at their next prompt or start\n" ||
				strings.Contains(out, "already joined") || strings.Contains(out, setupSecret) {
				t.Errorf("%s %q: stdout = %q", code, args, out)
			}
		}
	}
}

// A banned member, or one with the old secret, is refused in the backend's
// own words, and is told nothing that says which of the two it is.
func TestTeamJoinOfAMemberPutOutPassesOnTheRefusal(t *testing.T) {
	t.Parallel()
	f, top := memberFixture(t, "same@example.com")
	f.rec.answers["session list"] = []answer{{errObj: &protocol.ErrorObject{Code: protocol.CodeUnauthorized, Message: "not an active member of this team"}}}
	f.rec.answers["team join"] = []answer{{errObj: &protocol.ErrorObject{Code: protocol.CodeUnauthorized, Message: "join refused"}}}
	perr := wantCodeErr(t, Team(joinInv(f, top, setupSecret, true, nil)), protocol.CodeUnauthorized, "")
	if perr.Message != "join refused" || strings.Contains(f.out.String(), "joined team") {
		t.Fatalf("refusal %+v, stdout %q", perr, f.out.String())
	}
}

// A machine that lost its credential is made a member anew: it is told so,
// and that the one it was may still be on the roster, never that it is back.
func TestTeamJoinOfAMemberWithNoCredentialSaysItIsANewOne(t *testing.T) {
	t.Parallel()
	for _, args := range [][]string{{"join"}, {"join", "--label", "Alice of Ops"}} {
		f, top := memberFixture(t, "same@example.com")
		f.rec.answers["session list"] = []answer{{errObj: &protocol.ErrorObject{Code: protocol.CodeUnauthenticated, Message: "no usable credential for this profile"}}}
		f.rec.answers["team join"] = []answer{{result: `{"team_ref":"` + setupTeamRef + `","team_name":"devs","principal_ref":"p_another","rejoined":false}`}}
		iv := joinInv(f, top, setupSecret, true, nil)
		iv.Args = args
		if err := Team(iv); err != nil {
			t.Fatal(err)
		}
		if out := f.out.String(); !strings.Contains(out, "\njoined as a new member of team \"devs\" ("+setupTeamRef+")") ||
			!strings.Contains(out, "the member this machine was before [p_keep] could not be used again") || strings.Contains(out, "rejoined") {
			t.Errorf("%q: stdout = %q", args, out)
		}
	}
}

// What keeps this machine from asking is said as it is, and is not a
// backend that did not answer.
func TestTeamJoinOfAMemberPassesOnWhatKeepsItFromAsking(t *testing.T) {
	t.Parallel()
	f, top := memberFixture(t, "same@example.com")
	f.rec.answers["session list"] = []answer{{errObj: &protocol.ErrorObject{Code: protocol.CodeConfig, Message: "credential.json is readable by others"}}}
	if perr := wantCodeErr(t, Team(joinInv(f, top, setupSecret, true, nil)), protocol.CodeConfig, ""); perr.Message != "credential.json is readable by others" || f.out.String() != "" {
		t.Fatalf("refusal %+v, stdout %q", perr, f.out.String())
	}
}

// A backend that does not answer says nothing of the membership: nobody is
// told that they were put out, and no secret is read or sent. A command
// that was given the secret, or a label to change, fails with what kept it
// from the backend.
func TestTeamJoinOfAMemberWhenTheBackendDoesNotAnswer(t *testing.T) {
	t.Parallel()
	silent := answer{errObj: &protocol.ErrorObject{Code: protocol.CodeUnavailable, Message: "backend unavailable", Retryable: true}}
	for _, c := range []struct {
		args  []string
		fails bool
	}{
		{[]string{"join"}, false},
		{[]string{"join", "--label", "same@example.com"}, false},
		{[]string{"join", "--label", "Alice of Ops"}, true},
		{[]string{"join", "--secret-file"}, true},
	} {
		f, top := memberFixture(t, "same@example.com")
		f.rec.answers["session list"] = []answer{silent}
		iv := joinInv(f, top, setupSecret, true, nil)
		iv.Args = c.args
		if c.args[len(c.args)-1] == "--secret-file" {
			file := filepath.Join(f.dirs.Root, "join.secret")
			writeSecretFile(t, file, setupSecret)
			iv.Args = append(slices.Clone(c.args), file)
		}
		iv.Deps.ReadSecret = func() (string, error) {
			t.Errorf("%q asked for the secret", c.args)
			return "", nil
		}
		err := Team(iv)
		out := f.out.String()
		if c.fails {
			_ = wantCodeErr(t, err, protocol.CodeUnavailable, "")
		} else if err != nil || !strings.HasPrefix(out, "already joined: ") || !strings.Contains(out, "is not known, because it did not answer") {
			t.Errorf("%q: %v, stdout %q", c.args, err, out)
		}
		if strings.Contains(out, "no longer accepts") || slices.Contains(f.rec.verbs(), "team join") {
			t.Errorf("%q: stdout %q, spawned %q", c.args, out, f.rec.verbs())
		}
	}
}
