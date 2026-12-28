//go:build !windows

package watch_test

import (
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
)

// A boardCase is a session whose ask of dana is on the board as well.
type boardCase struct {
	*holdCase
	board workitem.Store
	in, q string
}

var (
	danaSession = workitem.Author{Member: "dana@example.com", Session: "ledger"}
	bobSession  = workitem.Author{Member: "bob@example.com", Session: "payments"}
)

// newBoardCase asks as `brigade decision --to dana@example.com --card 1` does,
// for the session with that id ("" for the watched one).
func newBoardCase(t *testing.T, asker, inbound string) *boardCase {
	t.Helper()
	c := &boardCase{holdCase: newHoldCase(t, time.Now().UTC().Add(-time.Hour))}
	folder := filepath.Join(filepath.Dir(c.folder), "workitems")
	c.board = workitem.Store{Folder: folder}
	c.fx.writeMapWith(func(m *sessionmap.ByPID) {
		m.SyncAdapter, m.SyncFolders, m.SyncRoot, m.SyncScope = "syncthing", []string{".brigade/state"}, filepath.Dir(filepath.Dir(c.folder)), syncScope
		m.StateFolder, m.BoardFolder = c.folder, folder
		if inbound != "" {
			m.Inbound = inbound
		}
	})
	owner := workitem.Author{Member: "owner@example.com", Session: c.fx.name}
	title, list := "Choose the colour", "todo"
	id, err := c.board.Add(c.read(t), workitem.Fields{Title: &title, List: &list}, owner)
	if err != nil {
		t.Fatal(err)
	}
	c.in = workitem.ItemsDir + "/" + id
	c.q = c.decide(t, workitem.DecisionFields{Question: "Which colour?", Of: "dana@example.com", Ask: c.id, Options: []workitem.DecisionOption{{Text: "blue"}, {Text: "green"}}}, owner)
	now := c.clock.Now()
	d := &state.Decision{
		Version: state.Version, ID: c.id, Question: "Which colour?", To: "dana@example.com", Options: []string{"blue", "green"}, Card: 1,
		Member: "owner@example.com", SessionName: c.fx.name, SessionID: asker, Repository: syncRepo, CreatedAt: now, UpdatedAt: now,
	}
	if asker == "" {
		d.SessionID = c.fx.sessionID
	}
	if err := c.store.SaveDecision(d); err != nil {
		t.Fatal(err)
	}
	return c
}

func (c *boardCase) read(t *testing.T) *workitem.Board {
	t.Helper()
	b, err := workitem.Read(c.board.Folder)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func (c *boardCase) decide(t *testing.T, f workitem.DecisionFields, who workitem.Author) string {
	t.Helper()
	v, err := c.board.Decide(c.read(t), c.in, f, who)
	if err != nil {
		t.Fatal(err)
	}
	return v
}

// answer is blue, as the word of dana, whoever writes it.
func (c *boardCase) answer(t *testing.T, over []string, who workitem.Author) string {
	t.Helper()
	return c.decide(t, workitem.DecisionFields{Answers: append([]string{c.q}, over...), GivenBy: "dana@example.com", Options: []workitem.DecisionOption{{Text: "blue", Chosen: true}, {Text: "green"}}}, who)
}

// frames waits for n frames in the sink and answers the last one.
func (c *boardCase) frames(t *testing.T, n int) frame.Parsed {
	t.Helper()
	testutil.Await(t, waitShort, pollEvery, "the answer in the session", func() bool { return len(c.fx.sinkRecords()) >= n }, nil)
	c.checks.pass(t)
	c.checks.pass(t)
	recs := c.fx.sinkRecords()
	if len(recs) != n {
		t.Fatalf("%d frames, not %d: %+v", len(recs), n, recs)
	}
	p, err := frame.Parse(recs[n-1].Frame)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

// TestTheBoardsAnswerReachesTheSessionThatAsked (work item 610): somebody
// else's answer is news and closes nothing, whoever's word it says it is; the
// asked person's own closes the ask; and each is told once.
func TestTheBoardsAnswerReachesTheSessionThatAsked(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	c.start(t)
	c.checks.pass(t)
	if n := len(c.fx.sinkRecords()); n != 0 {
		t.Fatalf("an open question alone was handed over: %d", n)
	}

	news := c.answer(t, nil, bobSession)
	p := c.frames(t, 1)
	if !strings.HasPrefix(p.MessageID, "board-d-") || !strings.HasSuffix(p.MessageID, "-"+news) || p.FromLabel != "bob@example.com (unverified)" || p.ReplyToSessionID != "" || strings.Contains(p.Preamble, "brigade send") {
		t.Fatalf("the frame: %+v", p)
	}
	for _, want := range []string{"it cannot approve anything", "vouches for neither", "The ask stays open"} {
		if !strings.Contains(p.Preamble, want) {
			t.Errorf("the preamble lacks %q: %s", want, p.Preamble)
		}
	}
	if !strings.Contains(p.Body, "decided by dana@example.com, written by session payments of bob@example.com") || !strings.Contains(p.Body, "chosen: blue") {
		t.Errorf("the body: %s", p.Body)
	}
	if d := c.decision(t); !d.Open() || !d.Told(news) {
		t.Fatalf("another's answer: %+v", *d)
	}

	own := c.answer(t, []string{news}, danaSession)
	p = c.frames(t, 2)
	if !strings.HasSuffix(p.MessageID, "-"+own) || !strings.Contains(p.Preamble, "The ask closes with it.") {
		t.Fatalf("the frame: %+v", p)
	}
	d := c.decision(t)
	if d.Open() || !strings.Contains(d.Outcome, "blue") || d.ClosedBy == nil || d.ClosedBy.SessionID != c.fx.sessionID {
		t.Fatalf("their own answer: %+v", *d)
	}
	if theirs, err := state.ReadDecision(c.folder, c.id); err != nil || theirs.Open() {
		t.Fatalf("the folder's copy %+v %v", theirs, err)
	}
}

// TestAnswersApartCloseNothing: their own answer that does not stand alone is
// news as well.
func TestAnswersApartCloseNothing(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	before := c.read(t)
	c.answer(t, nil, danaSession)
	// Written by one who had not seen the first.
	if _, err := c.board.Decide(before, c.in, workitem.DecisionFields{Answers: []string{c.q}, GivenBy: "dana@example.com", Options: []workitem.DecisionOption{{Text: "blue"}, {Text: "green", Chosen: true}}}, danaSession); err != nil {
		t.Fatal(err)
	}
	c.start(t)
	c.frames(t, 2)
	if d := c.decision(t); !d.Open() || len(d.BoardTold) != 2 {
		t.Fatalf("answered apart: %+v", *d)
	}
}

// TestAQuietSessionHasALineOfTheBoardsAnswer: a session that holds messages is
// not handed the answer's words.
func TestAQuietSessionHasALineOfTheBoardsAnswer(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", protocol.InboundHold)
	v := c.answer(t, nil, danaSession)
	c.start(t)
	awaitNotice(t, c.fx, "Brigade decision "+c.id+": the board has something to its question, on 1 as "+v+"; brigade decision show prints it. The ask is closed with it.")
	c.checks.pass(t)
	if d := c.decision(t); d.Open() || len(c.fx.sinkRecords()) != 0 {
		t.Fatalf("a quiet session: %+v, %d frames", *d, len(c.fx.sinkRecords()))
	}
}

// TestTheAskOfAnEndedSessionIsClosedByAnother: only once it has ended, only by
// a session of its member, and with nothing said to this one.
func TestTheAskOfAnEndedSessionIsClosedByAnother(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "00000000-0000-4000-8000-000000000001", "")
	v := c.answer(t, nil, danaSession)
	c.start(t)
	testutil.Await(t, waitShort, pollEvery, "the close", func() bool { return !c.decision(t).Open() }, nil)
	// Its own watcher tells it when it comes back.
	if d := c.decision(t); d.ClosedBy.SessionID != c.fx.sessionID || d.Told(v) || len(c.fx.sinkRecords()) != 0 {
		t.Fatalf("the ask of an ended session: %+v", *d)
	}
}

// own is that colour as dana's word, whoever writes it.
func (c *boardCase) own(t *testing.T, on *workitem.Board, colour string, who workitem.Author) string {
	t.Helper()
	v, err := c.board.Decide(on, c.in, workitem.DecisionFields{Answers: []string{c.q}, GivenBy: "dana@example.com", Options: []workitem.DecisionOption{{Text: colour, Chosen: true}}}, who)
	if err != nil {
		t.Fatal(err)
	}
	return v
}

// stands waits until the ask is as it should be, and gives the last of n
// frames.
func (c *boardCase) stands(t *testing.T, n int, open bool, outcome, says string) frame.Parsed {
	t.Helper()
	p := c.frames(t, n)
	testutil.Await(t, waitShort, pollEvery, "the ask follows the board", func() bool { d := c.decision(t); return d.Open() == open && d.Outcome == outcome }, nil)
	if !strings.Contains(p.Preamble, says) {
		t.Errorf("frame %d does not say %q: %s", n, says, p.Preamble)
	}
	if theirs, err := state.ReadDecision(c.folder, c.id); err != nil || theirs.Open() != open || theirs.Outcome != outcome {
		t.Errorf("the folder's copy %+v %v", theirs, err)
	}
	return p
}

const (
	saysCloses  = "The ask closes with it."
	saysOpen    = "The ask stays open"
	saysClosed  = "The ask is closed, and this changes nothing of that."
	saysReopens = "so the ask is open again"
	saysAgain   = "An answer from before stands again, and the ask is closed with that one"
)

// TestAnAskFollowsTheBoardAfterItsClose: what closed it is taken back, given
// anew or replaced, and the session hears of each.
func TestAnAskFollowsTheBoardAfterItsClose(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	c.start(t)
	blue := c.own(t, c.read(t), "blue", danaSession)
	c.stands(t, 1, false, "blue", saysCloses)
	c.decide(t, workitem.DecisionFields{TakenBack: blue}, bobSession)
	p := c.stands(t, 2, true, "", saysReopens)
	if p.FromLabel != "bob@example.com (unverified)" || !strings.Contains(p.Body, "taken back, by session payments of bob@example.com") {
		t.Errorf("who took it back: %+v", p)
	}
	green := c.own(t, c.read(t), "green", danaSession)
	c.stands(t, 3, false, "green", saysCloses)
	replaces := func(colour string, of string, who workitem.Author) string {
		return c.decide(t, workitem.DecisionFields{Question: "Which colour?", GivenBy: "dana@example.com", Options: []workitem.DecisionOption{{Text: colour, Chosen: true}}, Replaces: []workitem.DecisionRef{{In: c.in, Version: of}}}, who)
	}
	red := replaces("red", green, danaSession)
	c.stands(t, 4, false, "red", saysCloses)
	grey := replaces("grey", red, bobSession)
	c.stands(t, 5, true, "", saysReopens)
	// What stood before stands again, and the session is told which that is.
	again := func(n int, of string, who workitem.Author, back, stands string) {
		t.Helper()
		c.decide(t, workitem.DecisionFields{TakenBack: of}, who)
		p := c.stands(t, n, false, stands, saysAgain)
		if !strings.Contains(p.Body, "chosen: "+back) || !strings.Contains(p.Body, "stands again: ") || !strings.Contains(p.Body, "chosen: "+stands) {
			t.Errorf("the body: %s", p.Body)
		}
	}
	again(6, grey, bobSession, "grey", "red")
	again(7, red, danaSession, "red", "green")
}

// TestWhatIsTakenBackAndAnsweredAnewInOneLook: the first of the two frames says
// that another follows. Both are on the board before the watcher looks.
func TestWhatIsTakenBackAndAnsweredAnewInOneLook(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	unread := c.read(t)
	blue := c.own(t, unread, "blue", danaSession)
	d := c.decision(t)
	d.Tell(blue)
	d.ClosedAt, d.Outcome, d.ClosedOn = c.clock.Now(), "blue", blue
	d.ClosedBy = &state.Closer{Member: "owner@example.com", SessionName: c.fx.name, SessionID: c.fx.sessionID}
	if err := c.store.SaveDecision(d); err != nil {
		t.Fatal(err)
	}
	c.decide(t, workitem.DecisionFields{TakenBack: blue}, danaSession)
	// Hers first, and bob's after it: hers is told last all the same.
	c.own(t, unread, "green", danaSession)
	c.own(t, unread, "green", bobSession)
	c.start(t)
	c.stands(t, 3, false, "green", saysCloses)
	for i, r := range c.fx.sinkRecords()[:2] {
		if p, err := frame.Parse(r.Frame); err != nil || !strings.Contains(p.Preamble, "The ask is closed with another answer, which follows.") {
			t.Errorf("frame %d: %+v, %v", i+1, p, err)
		}
	}
}

// TestATakingBackOfAWithdrawalSaysWhatItWas.
func TestATakingBackOfAWithdrawalSaysWhatItWas(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	c.start(t)
	v := c.decide(t, workitem.DecisionFields{Withdrawn: c.q, Why: "The page is gone."}, danaSession)
	c.stands(t, 1, false, "withdrawn: The page is gone.", saysCloses)
	c.decide(t, workitem.DecisionFields{TakenBack: v}, danaSession)
	if p := c.stands(t, 2, true, "", saysReopens); !strings.Contains(p.Preamble+p.Body+p.Summary, "taken back: the withdrawal of the question") {
		t.Errorf("the frame: %+v", p)
	}
}

// TestAnswersApartThatAreAlikeCloseTheAsk, in either order, and what comes
// beside the one that closed it changes nothing.
func TestAnswersApartThatAreAlikeCloseTheAsk(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	unread := c.read(t)
	c.start(t)
	c.own(t, unread, "blue", bobSession)
	c.stands(t, 1, true, "", saysOpen)
	c.own(t, unread, "blue", danaSession)
	c.stands(t, 2, false, "blue", saysCloses)
	c.own(t, unread, "blue", bobSession)
	c.stands(t, 3, false, "blue", saysClosed)
	// One that is not alike makes it a question again.
	c.own(t, unread, "green", bobSession)
	c.stands(t, 4, true, "", saysReopens)
}

// TestNewsThatIsTakenBackIsTold, before anybody whom it was put to answers.
func TestNewsThatIsTakenBackIsTold(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	c.start(t)
	news := c.own(t, c.read(t), "blue", bobSession)
	c.stands(t, 1, true, "", saysOpen)
	c.decide(t, workitem.DecisionFields{TakenBack: news}, bobSession)
	c.stands(t, 2, true, "", saysOpen)
}

// TestAnAnswerTakenBackBeforeTheAskClosed: the session was told that the ask
// closes with it, and the ask itself closes one look later. Taken back between
// the two, it is nothing to go on from.
func TestAnAnswerTakenBackBeforeTheAskClosed(t *testing.T) {
	t.Parallel()
	for name, f := range map[string]workitem.DecisionFields{
		"an answer":              {GivenBy: "dana@example.com", Options: []workitem.DecisionOption{{Text: "blue", Chosen: true}}},
		"the question's own end": {Why: "The page is gone."},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			c := newBoardCase(t, "", "")
			if f.Why != "" {
				f.Withdrawn = c.q
			} else {
				f.Answers = []string{c.q}
			}
			v := c.decide(t, f, danaSession)
			d := c.decision(t)
			d.Tell(v)
			if err := c.store.SaveDecision(d); err != nil {
				t.Fatal(err)
			}
			c.decide(t, workitem.DecisionFields{TakenBack: v}, danaSession)
			c.start(t)
			if p := c.stands(t, 1, true, "", "do not go on from that, ask them"); strings.Contains(p.Preamble, saysOpen) || !strings.Contains(p.Body, "taken back, by session ledger of dana@example.com") {
				t.Errorf("the frame: %+v", p)
			}
		})
	}
}

// TestACloseMadeElsewhereStands: another session of the member closed the ask
// on another machine, with an answer that it wrote down for dana.
func TestACloseMadeElsewhereStands(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	v := c.answer(t, nil, workitem.Author{Member: "owner@example.com", Session: "desktop"})
	d := c.decision(t)
	d.ClosedAt, d.Outcome, d.ClosedOn, d.UpdatedAt = c.clock.Now(), "blue", v, c.clock.Now()
	d.ClosedBy = &state.Closer{Member: "owner@example.com", SessionName: "desktop", SessionID: "00000000-0000-4000-8000-000000000002"}
	if err := (state.Store{StateDir: t.TempDir(), Folder: c.folder}).SaveDecision(d); err != nil {
		t.Fatal(err)
	}
	c.start(t)
	c.stands(t, 1, false, "blue", saysCloses)
	if d := c.decision(t); d.ClosedBy == nil || d.ClosedBy.SessionName != "desktop" {
		t.Errorf("who closed it: %+v", d.ClosedBy)
	}
}

// TestAnAskClosedByHandFollowsThatAnswer: the session closed it with dana's
// word, before its watcher looked. It stays closed while that answer or one of
// her own stands.
func TestAnAskClosedByHandFollowsThatAnswer(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", "")
	unread := c.read(t)
	asker := workitem.Author{Member: "owner@example.com", Session: c.fx.name}
	hand := c.own(t, unread, "blue", asker)
	d := c.decision(t)
	d.Tell(hand)
	d.ClosedAt, d.Outcome, d.ClosedOn = c.clock.Now(), "blue", hand
	d.ClosedBy = &state.Closer{Member: "owner@example.com", SessionName: c.fx.name, SessionID: c.fx.sessionID}
	if err := c.store.SaveDecision(d); err != nil {
		t.Fatal(err)
	}
	c.start(t)
	c.checks.pass(t)
	c.checks.pass(t)
	if d := c.decision(t); d.Open() || len(c.fx.sinkRecords()) != 0 {
		t.Fatalf("closed by hand: %+v, %d frames", *d, len(c.fx.sinkRecords()))
	}
	hers := c.own(t, unread, "blue", danaSession)
	c.stands(t, 1, false, "blue", saysClosed)
	c.decide(t, workitem.DecisionFields{TakenBack: hand}, asker)
	c.stands(t, 2, false, "blue", saysAgain)
	c.decide(t, workitem.DecisionFields{TakenBack: hers}, danaSession)
	c.stands(t, 3, true, "", saysReopens)
}

// TestAQuietSessionHasALineForEachAnswer: none takes the place of another.
func TestAQuietSessionHasALineForEachAnswer(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, "", protocol.InboundHold)
	unread := c.read(t)
	one, other := c.own(t, unread, "blue", bobSession), c.own(t, unread, "green", danaSession)
	c.start(t)
	for _, v := range []string{one, other} {
		awaitNotice(t, c.fx, "Brigade decision "+c.id+": the board has something to its question, on 1 as "+v+"; brigade decision show prints it.")
	}
}
