//go:build !windows

package foldersync

import (
	"os"
	"path/filepath"
	"strconv"
	"testing"

	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/syncthing"
	"github.com/appshapes/brigade/internal/testutil"
)

// TestMissing: the program is looked for on the PATH that is handed over
// and nowhere else, and a Syncthing that runs already is none that is
// missing.
func TestMissing(t *testing.T) {
	t.Parallel()
	dir, state := t.TempDir(), t.TempDir()
	path := []string{"PATH=" + dir}
	for adapter, program := range map[string]string{BundledAdapter: "syncthing", "rsync-ish": "brigade-sync-rsync-ish"} {
		if got := Missing(adapter, state, path); got != program {
			t.Errorf("%s with an empty PATH: %q, want %q", adapter, got, program)
		}
		testutil.WriteExecutable(t, filepath.Join(dir, program), []byte("#!/bin/sh\nexit 0\n"))
		if got := Missing(adapter, state, path); got != "" {
			t.Errorf("%s with its program there: %q", adapter, got)
		}
		if got := Missing(adapter, state, []string{"PATH=."}); got != program {
			t.Errorf("%s with a relative PATH: %q, want %q", adapter, got, program)
		}
	}
	pid := testutil.NewSleeper(t)
	info, err := procutil.Lookup(pid)
	if err != nil {
		t.Fatal(err)
	}
	home := syncthing.Home(state)
	if err := os.MkdirAll(home, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(home, "daemon.pid"), []byte(strconv.Itoa(pid)+" "+info.StartToken+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if got := Missing(BundledAdapter, state, nil); got != "" {
		t.Errorf("with a Syncthing that runs: %q", got)
	}
}
