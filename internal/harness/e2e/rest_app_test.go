//go:build !windows

package e2e

import (
	"context"
	"crypto"
	"crypto/rand"
	"crypto/rsa"
	"crypto/sha256"
	"crypto/tls"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"io"
	"io/fs"
	"math/big"
	"net/http"
	"net/http/cookiejar"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
)

// appAddress is where people know the app of these tests: not where the
// tests reach it, as behind a proxy.
const appAddress = "https://brigade.example.com"

// startProvider is a stand-in for Google. code is what it answers a sign-in
// with that began at address, for the account it is told.
func startProvider(t *testing.T) (origin string, code func(address, account string) (back string)) {
	t.Helper()
	key, err := rsa.GenerateKey(rand.Reader, 2048)
	if err != nil {
		t.Fatal(err)
	}
	b64 := base64.RawURLEncoding.EncodeToString
	var (
		mu     sync.Mutex
		tokens = map[string]string{}
	)
	mux := http.NewServeMux()
	server := httptest.NewServer(mux)
	t.Cleanup(server.Close)
	answer := func(w http.ResponseWriter, v any) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write(jsonOf(v))
	}
	mux.HandleFunc("GET /.well-known/openid-configuration", func(w http.ResponseWriter, _ *http.Request) {
		answer(w, map[string]string{
			"issuer": server.URL, "authorization_endpoint": server.URL + "/authorize",
			"token_endpoint": server.URL + "/token", "jwks_uri": server.URL + "/keys",
		})
	})
	mux.HandleFunc("GET /keys", func(w http.ResponseWriter, _ *http.Request) {
		answer(w, map[string]any{"keys": []map[string]string{{
			"kid": "k1", "kty": "RSA", "n": b64(key.N.Bytes()), "e": b64(big.NewInt(int64(key.E)).Bytes()),
		}}})
	})
	mux.HandleFunc("POST /token", func(w http.ResponseWriter, r *http.Request) {
		mu.Lock()
		defer mu.Unlock()
		answer(w, map[string]string{"id_token": tokens[r.PostFormValue("code")]})
	})
	return server.URL, func(address, account string) string {
		t.Helper()
		u, err := url.Parse(address)
		if err != nil {
			t.Fatal(err)
		}
		q := u.Query()
		head := b64([]byte(`{"alg":"RS256","kid":"k1"}`)) + "." + b64(jsonOf(map[string]any{
			"iss": server.URL, "aud": q.Get("client_id"), "exp": time.Now().Add(time.Hour).Unix(), "nonce": q.Get("nonce"),
			"sub": "number-of-" + account, "name": account + " at Google", "email": account + "@accounts.example",
		}))
		sum := sha256.Sum256([]byte(head))
		signature, err := rsa.SignPKCS1v15(rand.Reader, key, crypto.SHA256, sum[:])
		if err != nil {
			t.Fatal(err)
		}
		mu.Lock()
		defer mu.Unlock()
		tokens["code-"+account] = head + "." + b64(signature)
		back := strings.TrimPrefix(q.Get("redirect_uri"), appAddress)
		return back + "?" + url.Values{"state": {q.Get("state")}, "code": {"code-" + account}}.Encode()
	}
}

// An appBrowser is a browser at the server's app, with its cookies.
type appBrowser struct {
	t      *testing.T
	server string
	client *http.Client
	code   func(address, account string) string
}

func newAppBrowser(t *testing.T, server string, code func(address, account string) string) *appBrowser {
	t.Helper()
	jar, err := cookiejar.New(nil)
	if err != nil {
		t.Fatal(err)
	}
	return &appBrowser{t: t, server: server, code: code, client: &http.Client{
		Jar: jar,
		//nolint:gosec // G402: this test's own server on this machine, with the certificate it made for itself
		Transport:     &http.Transport{TLSClientConfig: &tls.Config{InsecureSkipVerify: true}},
		CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
	}}
}

func (a *appBrowser) send(method, target, body string) (status int, answer string) {
	a.t.Helper()
	req, err := http.NewRequestWithContext(context.WithoutCancel(a.t.Context()), method, a.server+target, strings.NewReader(body))
	if err != nil {
		a.t.Fatal(err)
	}
	if method == http.MethodPost {
		req.Header.Set("Content-Type", "application/json")
		req.Header.Set("Origin", appAddress)
		req.Header.Set("Brigade-App", "1")
	}
	res, err := a.client.Do(req)
	if err != nil {
		a.t.Fatal(err)
	}
	defer func() { _ = res.Body.Close() }()
	text, err := io.ReadAll(res.Body)
	if err != nil {
		a.t.Fatal(err)
	}
	return res.StatusCode, string(text)
}

// ask is a request of the app's page. reason is the refusal's, or its code.
func (a *appBrowser) ask(name string, body, into any) (reason string) {
	a.t.Helper()
	_, text := a.send(http.MethodPost, "/app/api/"+name, string(jsonOf(body)))
	var env struct {
		OK     bool            `json:"ok"`
		Result json.RawMessage `json:"result"`
		Error  struct {
			Code    string            `json:"code"`
			Details map[string]string `json:"details"`
		} `json:"error"`
	}
	if err := json.Unmarshal([]byte(text), &env); err != nil {
		a.t.Fatalf("%s answered %q", name, text)
	}
	if !env.OK {
		if why := env.Error.Details["reason"]; why != "" {
			return why
		}
		return env.Error.Code
	}
	if into != nil {
		if err := json.Unmarshal(env.Result, into); err != nil {
			a.t.Fatal(err)
		}
	}
	return ""
}

// signIn goes to the provider with a link and is sent back, or says why not.
func (a *appBrowser) signIn(account, link string, mine bool) (reason string) {
	a.t.Helper()
	_, secret, _ := strings.Cut(link, "#")
	var to struct {
		URL string `json:"url"`
	}
	body := map[string]any{"provider": "google", "link": secret}
	if mine {
		body["mine"] = true
	}
	if why := a.ask("sign-in", body, &to); why != "" {
		return why
	}
	status, page := a.send(http.MethodGet, a.code(to.URL, account), "")
	if status != http.StatusSeeOther {
		a.t.Errorf("%s was sent back to a %d\n%s", account, status, page)
	}
	return ""
}

// who is the person the browser is signed in as, in the one team there is; or
// "let go of by" and the team's name, once that team has removed them.
func (a *appBrowser) who() (person string, owner bool, reason string) {
	a.t.Helper()
	var me struct {
		Teams []struct {
			PersonID string `json:"person_id"`
			Owner    bool   `json:"owner"`
		} `json:"teams"`
		Left []struct {
			TeamName string `json:"team_name"`
		} `json:"left"`
	}
	if why := a.ask("me", struct{}{}, &me); why != "" {
		return "", false, why
	}
	if len(me.Teams) == 0 && len(me.Left) == 1 {
		return "", false, "let go of by " + me.Left[0].TeamName
	}
	if len(me.Teams) != 1 {
		a.t.Fatalf("signed in to %d teams, and let go of by %d", len(me.Teams), len(me.Left))
	}
	return me.Teams[0].PersonID, me.Teams[0].Owner, ""
}

// startServerWithApp starts the built server with its app, where people sign
// in through the stand-in for a provider.
func startServerWithApp(t *testing.T, bin, provider, clientSecret string) restBackend {
	t.Helper()
	dir := t.TempDir()
	write := func(name, content string) string {
		path := filepath.Join(dir, name)
		if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
			t.Fatal(err)
		}
		return path
	}
	return startServerOn(t, bin, dir, "--app-config", write("app.json", string(jsonOf(map[string]any{
		"address": appAddress,
		"providers": []map[string]string{{
			"name": "google", "client_id": "us", "client_secret_file": write("client-secret", clientSecret+"\n"), "stand_in": provider,
		}},
	}))))
}

// TestWhoOpensABoardInABrowserThroughTheRealBinary is work item 586 with the
// real binaries, the real server, and a stand-in for the provider alone.
//
//  1. With nothing on the board, `board open` opens it all the same, and the
//     board then has one file, however often it is run (work item 722). In a
//     session it prints the path of a page and no link. From alice's terminal
//     with no browser it prints the link, which signs her in as the person
//     her sessions already are, and as the owner. A second use of it lets
//     nobody in.
//  2. In a session `board invite` prints the path of a private file and not
//     the link. The link lets one person in, whom the board then names.
//  3. What the person and alice do to a work item in their browsers, each act
//     sent twice, alice's session reads with `brigade work-item show`: once,
//     with who did it, and in the order they gave the list.
//  4. alice sees the account and who invited it. The address, the account's
//     number, the links and the server's secret are in no log, in no file of
//     the board, and nothing but the two private files has a link.
//  5. She removes the person in her session. With the answer the browser is
//     given nothing of the board, and is told which team let the person go. There `invite --person` lets the same person in again, by a
//     link that is in a private file and not in what is printed.
//  6. Somebody whom she invites under her own name is let in, and what they
//     write is marked on her machine until she says, by `board part` with the
//     person, that they are somebody of their own.
func TestWhoOpensABoardInABrowserThroughTheRealBinary(t *testing.T) {
	t.Parallel()
	bin := os.Getenv(serverBinVar)
	if bin == "" {
		t.Skip("the app is the built server's: make server-test runs this")
	}
	needsServer(t, "0.17.0")
	const clientSecret = "the-clients-secret-MUST-NOT-LEAK"
	provider, code := startProvider(t)
	backend := startServerWithApp(t, bin, provider, clientSecret)
	b := newBoardTeam(t, backend, map[string]any{"board": true}, false)
	terminal := b.terminalEnv(b.configDir)
	board := func(args ...string) result {
		t.Helper()
		return b.runIn(b.checkout, terminal, "", append([]string{"board"}, args...)...)
	}

	// --- 1 ---
	for range 2 {
		if res := board("open", "--no-open"); res.exit != 0 || !strings.Contains(res.stdout, appAddress+"/app/join#") {
			t.Errorf("open with nothing on the board: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
		}
	}
	if first, err := filepath.Glob(filepath.Join(foldersync.BoardPath(b.stateDir, b.teamRef), "*", "*.json")); err != nil || len(first) != 1 {
		t.Errorf("the board begins with the files %v: %v", first, err)
	}
	b.startAlice()
	b.workItem(b.alice, "Early\n", "add", "--mine")
	alice := b.newSession("alice", "", "alice-again", "", "")
	b.restHook(alice, "session-start", alice.hookDoc("SessionStart", map[string]any{"source": "startup"}))
	aliceID := b.mustMap(alice).PersonID
	if !protocol.ValidPersonID(aliceID) {
		t.Fatalf("alice's session has the id %q", aliceID)
	}
	session := func(args ...string) result {
		t.Helper()
		return b.run(b.restEnv(alice), "", append([]string{"board"}, args...)...)
	}
	if res := session("open", "--no-open"); res.exit != 0 || strings.Contains(res.stdout+res.stderr, "#") || !strings.Contains(res.stdout, "wrote: file://") {
		t.Errorf("board open in a session: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	opened := jsonResult[struct {
		AppURL string `json:"app_url"`
		Link   string `json:"link"`
		Opened bool   `json:"opened"`
	}](t, board("open", "--no-open", "--json").stdout)
	if opened.Opened || opened.AppURL != appAddress+"/app/" || !strings.HasPrefix(opened.Link, appAddress+"/app/join#") {
		t.Fatalf("board open answered %+v", opened)
	}
	hers := newAppBrowser(t, backend.url, code)
	if why := hers.signIn("alice", opened.Link, false); why == "" {
		t.Error("alice was signed in without saying that the installation is hers")
	}
	if why := hers.signIn("alice", opened.Link, true); why != "" {
		t.Fatalf("alice was not signed in: %s", why)
	}
	if id, owner, why := hers.who(); id != aliceID || !owner || why != "" {
		t.Errorf("alice's browser is %q, owner %v, %s; her sessions are %s", id, owner, why, aliceID)
	}
	if why := newAppBrowser(t, backend.url, code).signIn("mallory", opened.Link, true); why != "link_used" {
		t.Errorf("the link used again: %q", why)
	}

	// --- 2 ---
	res := session("invite", "Dana Li")
	if res.exit != 0 || strings.Contains(res.stdout+res.stderr, "#") {
		t.Fatalf("board invite in a session: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	t.Logf("board invite in a session:\n%s", res.stdout)
	linkOf := func(res result) string {
		t.Helper()
		_, after, _ := strings.Cut(res.stdout, "wrote: the link, to ")
		path, _, _ := strings.Cut(after, ", which")
		info, err := os.Stat(path)
		if err != nil || info.Mode().Perm() != 0o600 {
			t.Fatalf("the invitation's file: %v, %v", info, err)
		}
		raw, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		return strings.TrimSpace(string(raw))
	}
	invitation := linkOf(res)
	danas := newAppBrowser(t, backend.url, code)
	if why := danas.signIn("dana", invitation, false); why != "" {
		t.Fatalf("Dana was not signed in: %s", why)
	}
	danaID, owner, why := danas.who()
	if danaID == aliceID || !protocol.ValidPersonID(danaID) || owner || why != "" {
		t.Fatalf("Dana's browser is %q, owner %v, %s", danaID, owner, why)
	}
	folder := b.mustMap(alice).BoardFolder
	testutil.Eventually(t, waitLong, pollEvery, func() bool {
		_ = b.titles(alice)
		names, _ := filepath.Glob(filepath.Join(folder, "people", danaID, "*"))
		return len(names) > 0
	})

	// --- 3 ---
	acts := 0
	act := func(who *appBrowser, act map[string]any) (id, place string) {
		t.Helper()
		acts++
		ask := map[string]any{"team_ref": b.teamRef, "act_id": fmt.Sprintf("0b5c1a52-7d0e-4c55-9b1e-%012d", acts), "act": act}
		var answer struct {
			Changed bool `json:"changed"`
			Item    struct {
				ID    string `json:"id"`
				Place string `json:"place"`
			} `json:"item"`
		}
		for range 2 {
			if why := who.ask("act", ask, &answer); why != "" || !answer.Changed {
				t.Fatalf("%v: changed %v, %s", act, answer.Changed, why)
			}
		}
		return answer.Item.ID, answer.Item.Place
	}
	id, place := act(danas, map[string]any{"do": "add", "title": "From the browser", "description": "Two\r\nlines."})
	// Dragged to the top of its list, and put back by an undo.
	listed := func(want ...string) {
		t.Helper()
		var titles []string
		testutil.Eventually(t, waitLong, pollEvery, func() bool {
			titles = b.titles(alice)
			return slices.Equal(titles, want)
		})
	}
	first := b.titles(alice)[0]
	listed(first, "2 From the browser")
	act(danas, map[string]any{"do": "move", "id": id, "list": "todo", "place": "top"})
	listed("2 From the browser", first)
	act(danas, map[string]any{"do": "move", "id": id, "list": "todo", "place": map[string]any{"back": place}})
	listed(first, "2 From the browser")
	act(danas, map[string]any{"do": "assign", "id": id, "to": map[string]any{"person_id": aliceID}})
	act(danas, map[string]any{"do": "tag", "id": id, "add": []string{"web, mail"}, "remove": []string{}})
	act(danas, map[string]any{"do": "comment", "id": id, "text": "Seen on the train."})
	act(hers, map[string]any{"do": "move", "id": id, "list": "doing"})
	act(danas, map[string]any{"do": "state", "id": id, "is": "done"})
	var shown string
	testutil.Eventually(t, waitLong, pollEvery, func() bool {
		shown = b.mustRun(b.restEnv(alice), "", "work-item", "show", "2").stdout
		return strings.Contains(shown, "ended: done")
	})
	t.Logf("what the app wrote, by `brigade work-item show`:\n%s", shown)
	for _, want := range []string{"From the browser", "Two\n    lines.", "Dana Li", "assigned to " + aliceLabel, "web, mail", "Seen on the train.", "moved to Doing"} {
		if !strings.Contains(shown, want) {
			t.Errorf("`brigade work-item show` has no %q", want)
		}
	}
	if n := strings.Count(shown, "Seen on the train."); n != 1 {
		t.Errorf("a comment sent twice is there %d times", n)
	}

	// --- 4 ---
	res = board("people")
	if res.exit != 0 || !strings.Contains(res.stdout, "dana@accounts.example") || !strings.Contains(res.stdout, "invited by "+aliceLabel) {
		t.Errorf("board people: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	t.Logf("board people:\n%s", res.stdout)
	_, hersSecret, _ := strings.Cut(opened.Link, "#")
	_, danasSecret, _ := strings.Cut(invitation, "#")
	private := []string{"@accounts.example", "number-of-", "at Google", hersSecret, danasSecret, clientSecret}
	nowhere := func(root string, but func(path string) bool) {
		t.Helper()
		read := 0
		err := filepath.WalkDir(root, func(path string, e fs.DirEntry, err error) error {
			if err != nil || !e.Type().IsRegular() || but(path) {
				return nil //nolint:nilerr // a file that went away meanwhile has nothing in it
			}
			text, err := os.ReadFile(path) //nolint:gosec // G122: walking the test's own tree
			if err != nil {
				return nil //nolint:nilerr // the same
			}
			read++
			for _, p := range private {
				if strings.Contains(string(text), p) {
					t.Errorf("%s has %q", path, p)
				}
			}
			return nil
		})
		if err != nil || read == 0 {
			t.Errorf("%s: %d files read, %v", root, read, err)
		}
	}
	// The harness's state holds the logs, the by-pid maps and the board.
	apart := filepath.Join(b.stateDirOf(alice), "app") + string(filepath.Separator)
	nowhere(b.stateDirOf(alice), func(path string) bool { return strings.HasPrefix(path, apart) })
	nowhere(folder, func(string) bool { return false })
	nowhere(filepath.Join(backend.dir, "server.log"), func(string) bool { return false })

	// --- 5 ---
	if res := session("remove", danaID[:8]); res.exit != 0 {
		t.Fatalf("board remove in a session: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	if _, _, why := danas.who(); why != "let go of by "+teamName {
		t.Errorf("Dana's browser after she was removed: %q", why)
	}
	if why := danas.ask("board", map[string]string{"team_ref": b.teamRef}, nil); why == "" {
		t.Error("Dana's browser is given the board after she was removed")
	}
	if id, _, why := hers.who(); id != aliceID {
		t.Errorf("alice's browser after that: %q, %s", id, why)
	}
	res = session("invite", "--person", danaID[:8])
	if res.exit != 0 || strings.Contains(res.stdout+res.stderr, "#") {
		t.Fatalf("board invite --person in a session: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	again := newAppBrowser(t, backend.url, code)
	if why := again.signIn("dana", linkOf(res), false); why != "" {
		t.Fatalf("Dana was not signed in again: %s", why)
	}
	if id, _, why := again.who(); id != danaID {
		t.Errorf("Dana let in again is %q, %s, and was %s", id, why, danaID)
	}

	// --- 6 ---
	res = session("invite", strings.ToUpper(aliceLabel))
	if res.exit != 0 || !strings.Contains(res.stdout, "name not confirmed") {
		t.Fatalf("board invite under alice's name: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	t.Logf("board invite under alice's name:\n%s", res.stdout)
	other := newAppBrowser(t, backend.url, code)
	if why := other.signIn("otto", linkOf(res), false); why != "" {
		t.Fatalf("the other alice was not signed in: %s", why)
	}
	otherID, _, why := other.who()
	if otherID == aliceID || !protocol.ValidPersonID(otherID) || why != "" {
		t.Fatalf("the other alice's browser is %q, %s, and alice is %s", otherID, why, aliceID)
	}
	act(other, map[string]any{"do": "add", "title": "From the other alice"})
	marked := func(want bool) {
		t.Helper()
		testutil.Await(t, waitLong, pollEvery, fmt.Sprintf("a mark on what the other alice wrote: %v", want), func() bool {
			_ = b.titles(alice)
			shown := b.run(b.restEnv(alice), "", "work-item", "show", "3")
			return shown.exit == 0 && strings.Contains(shown.stdout, "From the other alice") && strings.Contains(shown.stdout, "not confirmed") == want
		}, b.boardState)
	}
	marked(true)
	res = board("people")
	if res.exit != 0 || !strings.Contains(res.stdout, "brigade board part") {
		t.Errorf("board people with the other alice: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	t.Logf("board people with the other alice:\n%s", res.stdout)
	if res := session("part", otherID[:8]); res.exit != 0 {
		t.Fatalf("board part of a person: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	marked(false)
	if id, _, why := other.who(); id != otherID {
		t.Errorf("the other alice is %q after the owner's word, %s, and was %s", id, why, otherID)
	}
}
