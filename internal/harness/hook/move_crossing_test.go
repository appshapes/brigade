//go:build !windows

package hook

import (
	"context"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/teammove"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
	"github.com/appshapes/brigade/internal/testutil/fakeregistry"
)

// What a prompt says of a session attached to nothing while a follow of its
// checkout is at work, has just ended, or came back without following (work
// item 594). The follow is a process of its own and writes while a prompt
// reads, so these tests run it at a chosen place in the prompt's order
// (Deps.MoveRead) and wait for nothing.

// noRecord is the old backend's answer while no move is recorded there.
func noRecord() map[string]any { return map[string]any{"team_ref": "team-1", "moved": false} }

// answersOfTheServer are a server that lets the machine in.
func answersOfTheServer() map[string][]fakeadapter.Response {
	return map[string][]fakeadapter.Response{
		"team join":        {joinOK()},
		"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))},
	}
}

// TestAFollowThatEndsBetweenAPromptsReadsIsNotToldAsAMismatch: the last
// follow found the server silent and left word of it; the server answers
// again, and a whole follow runs at one place between the prompt's reads. It
// writes the pin and then takes that word back. A prompt that held the old
// pin and then found no word said that the team file does not match, of a
// checkout that had just followed. Now it reads the pin again after the
// rest: it says the follow's line and connects, in that same prompt.
func TestAFollowThatEndsBetweenAPromptsReadsIsNotToldAsAMismatch(t *testing.T) {
	t.Parallel()
	for _, at := range []string{moveReadPin, moveReadMark, moveReadAttempt} {
		t.Run("after the "+at, func(t *testing.T) {
			t.Parallel()
			f := newMemberFixture(t)
			f.labelOldBinding()
			f.moveTeamFile("team-1")
			before, tf := f.checkoutPin(), f.movedFile()
			f.useMoveSeam(movedDoc(movedURL, movedPin), map[string][]fakeadapter.Response{"team join": {errResp(protocol.CodeUnavailable, "")}})
			if exit, out, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 || !slices.Equal(lines(out), []string{newBackendSilentLine}) {
				t.Fatalf("the start: exit %d, lines %q", exit, lines(out))
			}
			if got := f.prompted(); !slices.Equal(got, []string{movedRetryLine, newBackendSilentLine}) {
				t.Fatalf("the prompt after the start: %q", got)
			}
			child := f.spawner.followed()[0]
			f.runFollow(child)

			f.useMoveSeam(movedDoc(movedURL, movedPin), answersOfTheServer())
			f.now = f.now.Add(registerRetryInterval)
			ran := 0
			f.deps.MoveRead = func(what string) {
				if what == at {
					ran++
					f.runFollow(child)
				}
			}
			got := f.prompted()
			if pin := f.checkoutPin(); ran != 1 || !pin.Matches(tf) {
				t.Fatalf("the follow ran %d times between the reads, and the pin is %+v: the test holds nothing", ran, pin)
			}
			if len(got) < 2 || got[0] != followedLine(tf, &before, true, "brigade") || !strings.Contains(got[1], "(brigade-sess-1)") {
				t.Fatalf("the prompt whose reads a follow crossed: %q, want the follow's line and then the context line", got)
			}
			if n := len(f.spawner.followed()); n != 1 {
				t.Fatalf("%d follows were started, want none by the prompt that found the checkout followed", n)
			}
			if exists(config.MoveNotFollowedMark(f.stateDir, f.configDir, f.canon())) || exists(config.MoveFollowedMark(f.stateDir, f.configDir, f.canon())) {
				t.Fatal("a mark of the follow is left")
			}
		})
	}
}

// TestNoPromptSaysAMismatchWhileAFollowIsAtWork: nobody had recorded the
// move when the session started, so the start said that the file does not
// match. The administrator records it. The prompt that starts the follow
// says that the backend is being asked and nothing of a mismatch, and so
// does every other prompt until the follow is over, one of a second session
// that finds the follow started within the minute included.
func TestNoPromptSaysAMismatchWhileAFollowIsAtWork(t *testing.T) {
	t.Parallel()
	f := newMemberFixture(t)
	f.labelOldBinding()
	f.moveTeamFile("team-1")
	f.useMoveSeam(noRecord(), nil)
	if exit, out, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 || !slices.Equal(lines(out), []string{driftLine}) {
		t.Fatalf("a start before the record: exit %d, lines %q", exit, lines(out))
	}
	f.useMoveSeam(movedDoc(movedURL, movedPin), answersOfTheServer())
	if got := f.prompted(); !slices.Equal(got, []string{movedRetryLine}) {
		t.Fatalf("the prompt that started the follow: %q", got)
	}
	// The follow has not run yet: it is at work. The session's own retry
	// stamp is taken away, as a session with none would come to the same
	// place within the minute.
	for range 2 {
		f.dropRetryStamp()
		if got := f.prompted(); len(got) != 0 {
			t.Fatalf("a prompt while the follow is at work: %q, want nothing", got)
		}
	}
	follows := f.spawner.followed()
	if len(follows) != 1 {
		t.Fatalf("%d follows, want 1", len(follows))
	}
	f.runFollow(follows[0])
	if got := f.prompted(); len(got) < 2 || !strings.Contains(got[1], "(brigade-sess-1)") {
		t.Fatalf("the prompt after the follow: %q", got)
	}
}

// TestAFileNobodyVouchesForIsToldAtTheStartAndAfterTheFollow: a team file
// that names another backend with no record behind it. The member hears that
// it does not match at the session's start and at the first prompt after a
// follow came back without following, and the session is attached to nothing
// all the while. The prompt that says it starts no follow, so the line is
// never said beside one that is at work; the very next prompt starts the
// next, with no minute to wait, because the one before it asked nobody.
// The same for a backend that did not answer the follow, which learned
// nothing: where it is gone for good, the join the line names is the way in.
func TestAFileNobodyVouchesForIsToldAtTheStartAndAfterTheFollow(t *testing.T) {
	t.Parallel()
	for name, silent := range map[string]bool{"no record": false, "the backend joined does not answer": true} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newMemberFixture(t)
			f.labelOldBinding()
			f.moveTeamFile("team-1")
			before := f.checkoutPin()
			seam := f.useMoveSeam(noRecord(), nil)
			if silent {
				joinedBackendSilent(f)
			}
			f.spawner.onFollow = func(spec SpawnSpec) { f.runFollow(spec) }
			still := func(when string) {
				t.Helper()
				if f.mapExists() || f.checkoutPin() != before {
					t.Fatalf("%s: a map is there: %v, pin %+v; want a session attached to nothing", when, f.mapExists(), f.checkoutPin())
				}
			}
			if exit, out, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 || !slices.Equal(lines(out), []string{driftLine}) {
				t.Fatalf("the start: exit %d, lines %q", exit, lines(out))
			}
			still("the start")
			for i, want := range []struct {
				lines   []string
				follows int
			}{{[]string{movedRetryLine}, 1}, {[]string{driftLine}, 1}, {nil, 2}, {[]string{driftLine}, 2}} {
				if got := f.prompted(); !slices.Equal(got, want.lines) || len(f.spawner.followed()) != want.follows {
					t.Fatalf("prompt %d: lines %q and %d follows, want %q and %d", i+1, got, len(f.spawner.followed()), want.lines, want.follows)
				}
				still("a prompt")
				if i%2 == 0 {
					// A follow was started: the retry waits its minute.
					if got := f.prompted(); len(got) != 0 || len(f.spawner.followed()) != want.follows {
						t.Fatalf("a prompt within the minute of follow %d: lines %q, %d follows", want.follows, got, len(f.spawner.followed()))
					}
					f.now = f.now.Add(registerRetryInterval)
				}
			}
			if on := newBackendCalls(seam, teamstore.Key("rest", movedURL, "team-1")); len(on) != 0 {
				t.Fatalf("the address nobody vouched for was sent %v", on)
			}
		})
	}
}

// TestAnOlderFollowsWordIsNotSaidWhileTheNextIsAtWork: a follow came back
// without following, and before this session's prompt another session of the
// checkout started the next one. The word of the first is older than the
// second's start, so the prompt says nothing of a mismatch until the second
// is over too.
func TestAnOlderFollowsWordIsNotSaidWhileTheNextIsAtWork(t *testing.T) {
	t.Parallel()
	f := newMemberFixture(t)
	f.labelOldBinding()
	f.moveTeamFile("team-1")
	f.useMoveSeam(noRecord(), nil)
	if _, out, _ := f.run(SubSessionStart, f.startDoc("startup")); !slices.Equal(lines(out), []string{driftLine}) {
		t.Fatalf("the start: %q", lines(out))
	}
	if got := f.prompted(); !slices.Equal(got, []string{movedRetryLine}) {
		t.Fatalf("the prompt that started the follow: %q", got)
	}
	child := f.spawner.followed()[0]
	f.runFollow(child)
	f.now = f.now.Add(registerRetryInterval)
	f.stampAttempt()
	if got := f.prompted(); len(got) != 0 {
		t.Fatalf("a prompt while the second follow is at work: %q, want nothing", got)
	}
	f.now = f.now.Add(registerRetryInterval / 2)
	f.runFollow(child)
	f.now = f.now.Add(registerRetryInterval / 2)
	if got := f.prompted(); !slices.Equal(got, []string{driftLine}) {
		t.Fatalf("the prompt after the second follow: %q", got)
	}
}

// TestNoPromptSaysAMismatchWhileAnotherHoldsTheFollowsLock: a follow of the
// checkout came back without following. Before the next prompt a second
// session starts in the checkout and follows in its own run, which leaves no
// stamp of an attempt; or the member joins. Either holds the store's lock.
// The prompt then says nothing of a mismatch, and its own follow, which does
// not get the lock, leaves no word that nobody vouched for the file. Once
// the lock is free the word that was there is said.
func TestNoPromptSaysAMismatchWhileAnotherHoldsTheFollowsLock(t *testing.T) {
	t.Parallel()
	f := newMemberFixture(t)
	f.deps.FollowBudget = time.Second
	f.labelOldBinding()
	f.moveTeamFile("team-1")
	f.useMoveSeam(noRecord(), nil)
	if _, out, _ := f.run(SubSessionStart, f.startDoc("startup")); !slices.Equal(lines(out), []string{driftLine}) {
		t.Fatalf("the start: %q", lines(out))
	}
	f.spawner.onFollow = func(spec SpawnSpec) { f.runFollow(spec) }
	if got := f.prompted(); !slices.Equal(got, []string{movedRetryLine}) {
		t.Fatalf("the prompt that started the follow: %q", got)
	}
	mark := config.MoveNotFollowedMark(f.stateDir, f.configDir, f.canon())
	word, err := os.ReadFile(mark) //nolint:gosec // the fixture's own state directory
	if err != nil {
		t.Fatalf("the follow that came back left no word: %v", err)
	}
	lock, err := teammove.Lock(f.configDir, 0)
	if err != nil {
		t.Fatal(err)
	}
	for i := range 2 {
		f.now = f.now.Add(registerRetryInterval)
		if got := f.prompted(); len(got) != 0 || len(f.spawner.followed()) != i+2 {
			t.Fatalf("prompt %d while another holds the lock: %q, %d follows; want nothing said and a follow started", i+1, got, len(f.spawner.followed()))
		}
		if now, err := os.ReadFile(mark); err != nil || string(now) != string(word) { //nolint:gosec // as above
			t.Fatalf("a follow that did not get the lock changed the word that was there: %q, %v; it was %q", now, err, word)
		}
	}
	// A follow that could not be started is no reason to say it either.
	f.now = f.now.Add(registerRetryInterval)
	spawner := f.deps.Spawner
	f.deps.Spawner = noFollows{f.spawner}
	if got := f.prompted(); len(got) != 0 {
		t.Fatalf("a prompt that could start no follow while another holds the lock: %q", got)
	}
	f.deps.Spawner = spawner
	if err := lock.Unlock(); err != nil {
		t.Fatal(err)
	}
	// The attempt that started nothing left no stamp, and the two that did not
	// get the lock left no word: the first follow's is the last there is.
	f.now = f.now.Add(registerRetryInterval)
	if got := f.prompted(); !slices.Equal(got, []string{driftLine}) {
		t.Fatalf("the prompt after the lock was free: %q", got)
	}
}

// TestNoPromptSaysAMismatchBesideAStartThatHasNotTakenTheLock: a follow came
// back without following and left its word; the administrator then records
// the move, and a second session starts in the checkout. Before a start's
// follow takes the lock it asks its adapter who it is, and nothing shows a
// prompt that it is at work. So the start takes the word away first: a
// prompt of the first session at that moment says nothing of a mismatch,
// and the start follows.
func TestNoPromptSaysAMismatchBesideAStartThatHasNotTakenTheLock(t *testing.T) {
	t.Parallel()
	f := newMemberFixture(t)
	f.labelOldBinding()
	f.moveTeamFile("team-1")
	before, tf := f.checkoutPin(), f.movedFile()
	first, second := f.pid, testutil.NewSleeper(t)
	f.deps.Registry = fakeregistry.New(t, map[int]string{
		first:  fakeregistry.Observed(first, "payments-api", "busy", f.socket),
		second: fakeregistry.Observed(second, "billing", "busy", f.socket),
	})
	// The word is written as the child writes it, and by no hook of this test:
	// what an adapter says it is, is kept for the life of a process, so a
	// follow run here would spare the start the question that a start, a
	// process of its own, always asks.
	if err := adapterkit.MkdirPrivate(filepath.Join(f.stateDir, "state")); err != nil {
		t.Fatal(err)
	}
	f.stampAttempt()
	mark := mustJSON(followedMark{Version: followedMarkVersion, TeamKey: teamstore.Key(tf.Adapter, tf.URL, tf.TeamRef), FollowedAt: f.now, Reason: unvouched})
	if err := adapterkit.WriteAtomic(config.MoveNotFollowedMark(f.stateDir, f.configDir, f.canon()), mark); err != nil {
		t.Fatal(err)
	}
	f.now = f.now.Add(registerRetryInterval)

	f.useMoveSeam(movedDoc(movedURL, movedPin), answersOfTheServer())
	inner, asked := f.deps.Spawn, false
	f.deps.Spawn = func(ctx context.Context, spec adapterkit.SpawnSpec) (*adapterkit.SpawnResult, error) {
		if !asked {
			asked = true
			if verb := verbOf(spec.Argv); verb != "describe" || teammove.AtWork(f.configDir) {
				t.Errorf("the start's first question is %q, and the lock is held: %v; the test holds nothing", verb, teammove.AtWork(f.configDir))
			}
			f.pid = first
			if got := f.prompted(); !slices.Equal(got, []string{movedRetryLine}) {
				t.Errorf("a prompt beside a start that is about to follow: %q, want that Brigade is asking and nothing more", got)
			}
			f.pid = second
		}
		return inner(ctx, spec)
	}
	f.pid = second
	exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup"))
	if got := lines(out); exit != 0 || !asked || len(got) == 0 || got[0] != followedLine(tf, &before, true, "brigade") {
		t.Fatalf("the second session's start: exit %d, lines %q\n%s", exit, got, errOut)
	}
}

// TestAWordThatIsTakenAwayBesideAPromptIsNotToldAsAMismatch: a follow came
// back without following and left its word, and a prompt has read it. Before
// the prompt says it, a second session's start takes it away, as a start does
// before it follows, or another session's prompt does as it says it. The
// prompt that finds it gone says that Brigade is asking and nothing of a
// mismatch, for the start may see the file vouched for.
func TestAWordThatIsTakenAwayBesideAPromptIsNotToldAsAMismatch(t *testing.T) {
	t.Parallel()
	f := newMemberFixture(t)
	f.labelOldBinding()
	f.moveTeamFile("team-1")
	tf := f.movedFile()
	f.useMoveSeam(movedDoc(movedURL, movedPin), answersOfTheServer())
	if err := adapterkit.MkdirPrivate(filepath.Join(f.stateDir, "state")); err != nil {
		t.Fatal(err)
	}
	path := config.MoveNotFollowedMark(f.stateDir, f.configDir, f.canon())
	mark := mustJSON(followedMark{Version: followedMarkVersion, TeamKey: teamstore.Key(tf.Adapter, tf.URL, tf.TeamRef), FollowedAt: f.now, Reason: unvouched})
	if err := adapterkit.WriteAtomic(path, mark); err != nil {
		t.Fatal(err)
	}
	taken := false
	f.deps.MoveRead = func(what string) {
		if what == moveReadAttempt {
			taken = os.Remove(path) == nil
		}
	}
	if got := f.prompted(); !taken || !slices.Equal(got, []string{movedRetryLine}) {
		t.Fatalf("a prompt whose word was taken away (%v): %q, want that Brigade is asking and nothing more", taken, got)
	}
	if n := len(f.spawner.followed()); n != 1 {
		t.Fatalf("%d follows were started, want 1", n)
	}
}

// dropRetryStamp has the session's next prompt try its registration again
// within the minute, as a session that has not tried yet would.
func (f *fixture) dropRetryStamp() {
	f.t.Helper()
	if err := os.Remove(retryStampPath(f.stateDir, f.pid)); err != nil && !errors.Is(err, fs.ErrNotExist) {
		f.t.Fatal(err)
	}
}

// stampAttempt is what another session of the checkout leaves when it
// starts a follow now.
func (f *fixture) stampAttempt() {
	f.t.Helper()
	if err := adapterkit.WriteAtomic(config.MoveAttemptStamp(f.stateDir, f.configDir, f.canon()), []byte(f.now.Format(time.RFC3339Nano)+"\n")); err != nil {
		f.t.Fatal(err)
	}
}
