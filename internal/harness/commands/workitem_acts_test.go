package commands

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/boardcases"
	"github.com/appshapes/brigade/internal/protocol"
)

// The acts of the board's app (work item 588, ADR 0066). A person in a
// browser does what `brigade work-item` and `brigade roadmap` do, and
// server/crates/brigade-board judges it with rules of its own (act.rs). Each
// case of testdata/acts.json is one act and the command that does the same;
// this test runs the command and holds the committed answer to what it
// wrote or refused, and the crate's tests/acts.rs holds the act to that.
// `make board-cases` writes the answers.

const actsPath = "../workitem/testdata/acts.json"

type actCases struct {
	Files []boardcases.File `json:"files"`
	Acts  []*actCase        `json:"acts"`
}

type actCase struct {
	Rule    string         `json:"rule"`
	Act     jsontext.Value `json:"act"`
	Command []string       `json:"command"`
	Stdin   string         `json:"stdin,omitzero"`
	Flags   struct {
		List          string   `json:"list,omitzero"`
		To            string   `json:"to,omitzero"`
		Each          []string `json:"each,omitzero"`
		Tag           string   `json:"tag,omitzero"`
		Nobody        bool     `json:"nobody,omitzero"`
		NoDescription bool     `json:"no-description,omitzero"`
		Label         *string  `json:"label,omitzero"`
		Heading       *string  `json:"heading,omitzero"`
		None          bool     `json:"none,omitzero"`
		Back          bool     `json:"back,omitzero"`
		Not           bool     `json:"not,omitzero"`
		Since         *string  `json:"since,omitzero"`
		Correct       *string  `json:"correct,omitzero"`
		TakeBack      *string  `json:"take-back,omitzero"`
		Wording       bool     `json:"wording,omitzero"`
		Demand        bool     `json:"demand,omitzero"`
		Line          *string  `json:"line,omitzero"`
		Published     *string  `json:"published,omitzero"`
		Releases      []string `json:"release,omitzero"`
		Drops         []string `json:"drop,omitzero"`
		Project       string   `json:"project,omitzero"`
		Serves        []string `json:"serves,omitzero"`
		GivenBy       string   `json:"given-by,omitzero"`
		Given         string   `json:"given,omitzero"`
		Over          string   `json:"over,omitzero"`
		Settle        *string  `json:"settle,omitzero"`
		Replaces      []string `json:"replaces,omitzero"`
		For           *string  `json:"for,omitzero"`
		Onto          *string  `json:"onto,omitzero"`
	} `json:"flags,omitzero"`
	Gives actGives `json:"gives"`
}

// actGives is the one change the command wrote, without what the clock, the
// randomness and the writer gave it, or the reason it was refused with, or
// neither when the board was so already.
type actGives struct {
	In      string         `json:"in,omitzero"`
	Change  map[string]any `json:"change,omitzero"`
	Refused string         `json:"refused,omitzero"`
}

func (c *actCase) run(f *fixture) error {
	inv := f.inv(f.sessionEnv(), c.Stdin, c.Command[1:]...)
	switch c.Command[0] {
	case "roadmap":
		return Roadmap(inv, RoadmapOptions{List: c.Flags.List, Project: c.Flags.Project, Serves: c.Flags.Serves})
	case "project":
		return Project(inv, ProjectOptions{None: c.Flags.None, Back: c.Flags.Back, Settle: c.Flags.Settle})
	case "decision":
		return Decision(inv, DecisionOptions{GivenBy: c.Flags.GivenBy, Given: c.Flags.Given, Over: c.Flags.Over, Replaces: c.Flags.Replaces})
	case "release":
		return Release(inv, ProjectOptions{Back: c.Flags.Back, Line: c.Flags.Line, Published: c.Flags.Published, Not: c.Flags.Not})
	case "requirement":
		return Requirement(inv, ProjectOptions{
			None: c.Flags.None, Label: c.Flags.Label, Heading: c.Flags.Heading, Settle: c.Flags.Settle,
			Since: c.Flags.Since, Correct: c.Flags.Correct, TakeBack: c.Flags.TakeBack, Wording: c.Flags.Wording, Demand: c.Flags.Demand,
		})
	}
	if c.Command[1] == workItemFile {
		// A removed file can be put back for 30 days, and the cases' changes are of this one.
		inv.Deps.Now = func() time.Time { return time.Date(2026, 1, 2, 0, 0, 0, 0, time.UTC) }
	}
	return WorkItem(inv, WorkItemOptions{
		List: c.Flags.List, To: c.Flags.To, Each: c.Flags.Each, Tag: c.Flags.Tag, Nobody: c.Flags.Nobody, NoDescription: c.Flags.NoDescription,
		Not: c.Flags.Not, Releases: c.Flags.Releases, Project: c.Flags.Project, Drops: c.Flags.Drops, For: c.Flags.For, Settle: c.Flags.Settle,
		Onto: c.Flags.Onto,
	})
}

func changeFiles(t *testing.T, folder string) map[string]bool {
	t.Helper()
	found := map[string]bool{}
	for _, pattern := range []string{"*/*.json", "*/*/*.json"} {
		paths, err := filepath.Glob(filepath.Join(folder, filepath.FromSlash(pattern)))
		if err != nil {
			t.Fatal(err)
		}
		for _, path := range paths {
			found[path] = true
		}
	}
	return found
}

func (c *actCase) answer(t *testing.T, files []boardcases.File) actGives {
	t.Helper()
	f := newFixture(t)
	folder := f.withBoard(t)
	for i := range files {
		path := filepath.Join(folder, filepath.FromSlash(files[i].Path))
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(files[i].Text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	before := changeFiles(t, folder)
	if b := readBoard(t, folder); b.Skipped != 0 || len(b.Clashes()) != 0 {
		t.Fatalf("%d files skipped, %d clashes", b.Skipped, len(b.Clashes()))
	}
	var gives actGives
	if err := c.run(f); err != nil {
		var refused *protocol.Error
		if !errors.As(err, &refused) || refused.Details["reason"] == "" {
			t.Fatalf("%s: %v", c.Rule, err)
		}
		gives.Refused = refused.Details["reason"]
	}
	for path := range changeFiles(t, folder) {
		if before[path] {
			continue
		}
		if gives.Change != nil || gives.Refused != "" {
			t.Fatalf("%s: a change that should not be there: %s", c.Rule, path)
		}
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		if err := json.Unmarshal(data, &gives.Change); err != nil {
			t.Fatal(err)
		}
		in, err := filepath.Rel(folder, filepath.Dir(path))
		if err != nil {
			t.Fatal(err)
		}
		gives.In = filepath.ToSlash(in)
		if c.Command[1] == "add" || c.Flags.Demand {
			// The id of something new is random.
			gives.In, _, _ = strings.Cut(gives.In, "/")
			delete(gives.Change, "item")
		}
		for _, of := range []string{"v", "at", "by", "by_id", "session"} {
			delete(gives.Change, of)
		}
	}
	return gives
}

// hold compares the committed answer with the command's, and keeps that one.
func (c *actCase) hold(t *testing.T, files []boardcases.File, write bool) {
	t.Helper()
	gives := c.answer(t, files)
	had, err := json.Marshal(c.Gives, json.Deterministic(true))
	if err != nil {
		t.Fatal(err)
	}
	has, err := json.Marshal(gives, json.Deterministic(true))
	if err != nil {
		t.Fatal(err)
	}
	if string(had) != string(has) && !write {
		t.Errorf("%v gives\n%s\nand the committed case has\n%s\nafter a change of the rules run `make board-cases`", c.Command, has, had)
	}
	c.Gives = gives
}

func TestTheAppsActsAreTheCommands(t *testing.T) { //nolint:tparallel // the group runs by itself, its cases side by side
	t.Parallel()
	data, err := os.ReadFile(actsPath)
	if err != nil {
		t.Fatal(err)
	}
	var cases actCases
	if err := json.Unmarshal(data, &cases, json.RejectUnknownMembers(true)); err != nil {
		t.Fatal(err)
	}
	write := os.Getenv("BRIGADE_BOARD_ACTS") == "write"
	// The group ends when every case has.
	t.Run("acts", func(t *testing.T) { //nolint:paralleltest // its cases are parallel, and what follows waits for them
		for _, c := range cases.Acts {
			t.Run(c.Rule, func(t *testing.T) {
				t.Parallel()
				c.hold(t, cases.Files, write)
			})
		}
	})
	if !write || t.Failed() {
		return
	}
	data, err = json.Marshal(cases, jsontext.WithIndent("  "), json.Deterministic(true))
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(actsPath, append(data, '\n'), 0o644); err != nil { //nolint:gosec // a committed file of the repository
		t.Fatal(err)
	}
}
