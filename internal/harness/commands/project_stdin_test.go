package commands

import (
	"io"
	"testing"
	"time"
)

// TestAMarkDoesNotWaitForAStdinThatNobodyCloses: a host may hand a command
// one, and a mark that takes no words says what it says all the same.
func TestAMarkDoesNotWaitForAStdinThatNobodyCloses(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	f.say(t, Project, ProjectOptions{}, "", "add", "Lantern")
	f.say(t, Requirement, ProjectOptions{}, "One", "add", "Lantern")
	open, writer := io.Pipe()
	defer func() { _ = writer.Close() }()
	inv := f.inv(f.sessionEnv(), "", "mark", "Lantern", "R1", "holds")
	inv.In = open
	ended := make(chan error, 1)
	go func() { ended <- Requirement(inv, ProjectOptions{}) }()
	select {
	case err := <-ended:
		if err != nil {
			t.Fatal(err)
		}
	case <-time.After(time.Minute):
		t.Fatal("it waits for words that nobody sends")
	}
}
