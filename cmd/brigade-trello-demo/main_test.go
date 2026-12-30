package main

import (
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// there is a Trello that remembers what it was asked for.
type there struct {
	asked  []string
	by     []string
	bodies []map[string]any
	fails  string
}

func (th *there) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	token := r.Header.Get("Authorization")
	who := token[strings.LastIndex(token, "=")+1:]
	what := r.Method + " " + r.URL.Path
	body := map[string]any{}
	text, _ := io.ReadAll(r.Body)
	if len(text) > 0 {
		if err := json.Unmarshal(text, &body); err != nil {
			w.WriteHeader(http.StatusBadRequest)
			return
		}
	}
	th.asked, th.by, th.bodies = append(th.asked, what), append(th.by, strings.Trim(who, `"`)), append(th.bodies, body)
	if th.fails != "" && strings.HasPrefix(what, th.fails) {
		w.WriteHeader(http.StatusUnauthorized)
		_, _ = io.WriteString(w, "invalid token")
		return
	}
	id := fmt.Sprintf("id%d", len(th.asked))
	if what == "GET /members/me" {
		id = "member-" + strings.Trim(who, `"`)
	}
	_ = json.NewEncoder(w).Encode(map[string]string{"id": id, "shortUrl": "https://trello.example/b/made"})
}

func (th *there) count(prefix, suffix string) int {
	n := 0
	for _, one := range th.asked {
		if strings.HasPrefix(one, prefix) && strings.HasSuffix(one, suffix) {
			n++
		}
	}
	return n
}

func write(t *testing.T, name, text string) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), name)
	if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
	return path
}

func ran(t *testing.T, th *there, args ...string) (int, string, string) {
	t.Helper()
	server := httptest.NewServer(th)
	defer server.Close()
	var out, err strings.Builder
	code := run(t.Context(), args, server.URL, 0, &out, &err)
	return code, out.String(), err.String()
}

func TestTheBoardIsMadeWhole(t *testing.T) {
	th := &there{}
	key, kim, dana := write(t, "key", "the-key\n"), write(t, "kim", "kim-token\n"), write(t, "dana", "dana-token")
	code, out, said := ran(t, th, "--key-file", key, "--token-file", kim, "--token-file", dana)
	if code != 0 || out != "made: https://trello.example/b/made\n" {
		t.Fatalf("exit %d, %q, %q", code, out, said)
	}
	for _, want := range []struct {
		prefix, suffix string
		count          int
	}{
		{"POST /boards", "", 1},
		{"PUT /boards/", "/members/member-dana-token", 1},
		{"POST /lists", "", 5},
		{"POST /labels", "", 6},
		{"POST /cards", "/cards", 60},
		{"PUT /cards/", "", 12},
		// Kim's and Dana's. The other three have no token, so nothing is said in their name.
		{"POST /cards/", "/actions/comments", 3},
	} {
		if got := th.count(want.prefix, want.suffix); got != want.count {
			t.Errorf("%s…%s: %d, want %d", want.prefix, want.suffix, got, want.count)
		}
	}
	number, words := 0, map[string]string{}
	for at, what := range th.asked {
		switch {
		case what == "POST /cards":
			number++
			// The demo names it by its number.
			if number == 38 && th.bodies[at]["name"] != "Pay back a cancelled crossing without a call" {
				t.Errorf("card 38 is %v", th.bodies[at]["name"])
			}
		case strings.HasSuffix(what, "/actions/comments"):
			words[th.bodies[at]["text"].(string)] = th.by[at]
		}
	}
	for text, by := range map[string]string{
		"The bank says two working days. Can we promise three?":                          "dana-token",
		"It opens now when it was opened once before. Mira, can you try it on the 7:40?": "kim-token",
	} {
		if words[text] != by {
			t.Errorf("%q is by %q, want %q", text, words[text], by)
		}
	}
}

func TestARefusalNamesNoSecret(t *testing.T) {
	key, token := write(t, "key", "the-key"), write(t, "token", "the-token")
	for _, fails := range []string{"GET /members/me", "POST /boards", "POST /cards"} {
		code, out, said := ran(t, &there{fails: fails}, "--key-file", key, "--token-file", token)
		if code != 1 || out != "" || !strings.Contains(said, "Trello answered 401") {
			t.Errorf("%s: exit %d, %q, %q", fails, code, out, said)
		}
		if strings.Contains(said, "the-key") || strings.Contains(said, "the-token") {
			t.Errorf("%s: %q has a secret in it", fails, said)
		}
	}
}

func TestWhatItIsNotCalledWith(t *testing.T) {
	key := write(t, "key", "the-key")
	for _, args := range [][]string{nil, {"--key-file", key}, {"--token-file", key}, {"--key-file", key, "--token-file", key, "more"}} {
		if code, _, said := ran(t, &there{}, args...); code != 2 || said != usage {
			t.Errorf("%v: exit %d, %q", args, code, said)
		}
	}
	two := write(t, "two", "a\nb")
	if code, _, said := ran(t, &there{}, "--key-file", key, "--token-file", two); code != 1 || !strings.Contains(said, "does not hold one key or token") {
		t.Errorf("a file with two lines: exit %d, %q", code, said)
	}
}
