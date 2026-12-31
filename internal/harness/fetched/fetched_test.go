package fetched_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/fetched"
)

func TestClean(t *testing.T) {
	t.Parallel()
	for name, want := range map[string]string{
		"report.pdf":             "report.pdf",
		"Größe 2.png":            "Größe_2.png",
		"-rf":                    "_-rf",
		".bashrc":                "_.bashrc",
		"$(x) `y`;z&.txt":        "__x___y__z_.txt",
		"a\x00b\u202e\u200b.txt": "a_b__.txt",
		"con":                    "_con",
		"Com1.txt":               "_Com1.txt",
		"compass.txt":            "compass.txt",
		"..":                     "_",
		"":                       "_",
		"a/b\\c":                 "a_b_c",
	} {
		if got := fetched.Clean(name); got != want {
			t.Errorf("Clean(%q) = %q, want %q", name, got, want)
		}
	}
	for _, long := range []string{strings.Repeat("ö", 200) + ".tar.gz", "a." + strings.Repeat("b", 400)} {
		got := fetched.Clean(long)
		if len(got) > 181 || !strings.HasPrefix(long, got[:1]) || strings.ContainsRune(got, '\uFFFD') {
			t.Errorf("a long name is %d bytes: %q", len(got), got)
		}
	}
	if got := fetched.Clean(strings.Repeat("ö", 200) + ".tar.gz"); !strings.HasSuffix(got, "ö.tar.gz") && !strings.HasSuffix(got, ".gz") {
		t.Errorf("a long name lost its ending: %q", got)
	}
}

func TestPrune(t *testing.T) {
	t.Parallel()
	state, now := t.TempDir(), time.Now()
	put := func(id string, age time.Duration) string {
		t.Helper()
		path, err := fetched.Place(state, id, "a.txt")
		if err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, nil, 0o600); err != nil {
			t.Fatal(err)
		}
		for _, p := range []string{path, filepath.Dir(path)} {
			if err := os.Chtimes(p, now, now.Add(-age)); err != nil {
				t.Fatal(err)
			}
		}
		return path
	}
	young, old := put("0123456789abcdef", fetched.KeptFor-time.Minute), put("fedcba9876543210", fetched.KeptFor+time.Minute)
	fetched.Prune(state, now)
	if _, err := os.Stat(young); err != nil {
		t.Error(err)
	}
	if _, err := os.Stat(old); !os.IsNotExist(err) {
		t.Errorf("an old file is still there: %v", err)
	}
	// Its folder is new, now that something was deleted in it: it goes later.
	fetched.Prune(state, now.Add(2*time.Hour))
	if _, err := os.Stat(filepath.Dir(old)); !os.IsNotExist(err) {
		t.Errorf("the empty folder is still there: %v", err)
	}
	if _, err := os.Stat(young); !os.IsNotExist(err) {
		t.Errorf("the other one is still there two hours later: %v", err)
	}
	fetched.Prune(filepath.Join(state, "none"), now)
}
