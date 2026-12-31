package rest

import (
	"context"
	"io"
	"log/slog"
	"net"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// long is the bound of what is to come: it catches a hang.
const long = time.Minute

// reaching is a client of srv with its own bounds for a connection. Its
// dials go through dial, which has the number of the dial, from 1.
func reaching(t *testing.T, url string, again, whole time.Duration, dial func(ctx context.Context, nth int32, network, addr string) (net.Conn, error)) (*client, *atomic.Int32) {
	t.Helper()
	cl, err := newClient(url, "", nil, slog.New(slog.DiscardHandler))
	if err != nil {
		t.Fatal(err)
	}
	cl.again, cl.whole = again, whole
	dials := &atomic.Int32{}
	transport, ok := cl.http.Transport.(*http.Transport)
	if !ok {
		t.Fatalf("the client's transport is a %T", cl.http.Transport)
	}
	transport.DialContext = func(ctx context.Context, network, addr string) (net.Conn, error) {
		return dial(ctx, dials.Add(1), network, addr)
	}
	t.Cleanup(transport.CloseIdleConnections)
	return cl, dials
}

func dialed(ctx context.Context, network, addr string) (net.Conn, error) {
	return (&net.Dialer{}).DialContext(ctx, network, addr)
}

// counting is a server that answers with the body it was sent, and counts.
func counting(t *testing.T) (*httptest.Server, *atomic.Int32) {
	t.Helper()
	seen := &atomic.Int32{}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		// A request whose body breaks off is none.
		body, err := io.ReadAll(r.Body)
		if err != nil {
			return
		}
		seen.Add(1)
		_, _ = w.Write(body)
	}))
	t.Cleanup(srv.Close)
	return srv, seen
}

func wantAnswer(t *testing.T, cl *client) {
	t.Helper()
	resp, err := cl.post(t.Context(), "/v1/x", "", nil, []byte(`{"a":1}`))
	if err != nil {
		t.Fatalf("the request failed: %v", err)
	}
	if resp.status != http.StatusOK || string(resp.body) != `{"a":1}` {
		t.Errorf("the answer is %d %q", resp.status, resp.body)
	}
}

func wantReason(t *testing.T, err error, reason, says string) {
	t.Helper()
	perr := asProtocolError(err)
	if perr.Code != protocol.CodeUnavailable || perr.Details["reason"] != reason || !strings.Contains(perr.Message, says) {
		t.Errorf("the failure is %s %v %q, want unavailable, %s and %q", perr.Code, perr.Details, perr.Message, reason, says)
	}
}

// TestARequestThatHasNoConnectionTriesAnother is work item 801: a network
// that is silent for some seconds loses no request that begins in them.
func TestARequestThatHasNoConnectionTriesAnother(t *testing.T) {
	t.Parallel()
	t.Run("a later one comes about", func(t *testing.T) {
		t.Parallel()
		srv, seen := counting(t)
		over := t.Context()
		cl, dials := reaching(t, srv.URL, time.Millisecond, long, func(ctx context.Context, nth int32, network, addr string) (net.Conn, error) {
			if nth <= 2 {
				<-over.Done()
				return nil, over.Err()
			}
			return dialed(ctx, network, addr)
		})
		wantAnswer(t, cl)
		if dials.Load() < 2 || seen.Load() != 1 {
			t.Errorf("%d dials and %d requests, want another dial and one request", dials.Load(), seen.Load())
		}
	})
	t.Run("the first one comes about after all", func(t *testing.T) {
		t.Parallel()
		srv, seen := counting(t)
		over, second := t.Context(), make(chan struct{})
		cl, dials := reaching(t, srv.URL, time.Millisecond, long, func(ctx context.Context, nth int32, network, addr string) (net.Conn, error) {
			if nth == 1 {
				<-second
				return dialed(ctx, network, addr)
			}
			if nth == 2 {
				close(second)
			}
			<-over.Done()
			return nil, over.Err()
		})
		wantAnswer(t, cl)
		if dials.Load() < 2 || seen.Load() != 1 {
			t.Errorf("%d dials and %d requests, want another dial and one request", dials.Load(), seen.Load())
		}
	})
	t.Run("neither does", func(t *testing.T) {
		t.Parallel()
		srv, seen := counting(t)
		over := t.Context()
		cl, _ := reaching(t, srv.URL, time.Millisecond, 20*time.Millisecond, func(context.Context, int32, string, string) (net.Conn, error) {
			<-over.Done()
			return nil, over.Err()
		})
		_, err := cl.post(t.Context(), "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, reasonNoConnection, "could not reach the server: no connection in ")
		if seen.Load() != 0 {
			t.Errorf("%d requests, want none", seen.Load())
		}
	})
	t.Run("the caller has less time than the first one", func(t *testing.T) {
		t.Parallel()
		srv, _ := counting(t)
		over := t.Context()
		cl, dials := reaching(t, srv.URL, long, long, func(context.Context, int32, string, string) (net.Conn, error) {
			<-over.Done()
			return nil, over.Err()
		})
		ctx, cancel := context.WithTimeout(t.Context(), 5*time.Millisecond)
		defer cancel()
		_, err := cl.post(ctx, "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, reasonNoConnection, "no connection in ")
		if dials.Load() != 1 {
			t.Errorf("%d dials, want 1", dials.Load())
		}
	})
	t.Run("a refused one is said at once", func(t *testing.T) {
		t.Parallel()
		srv, _ := counting(t)
		cl, dials := reaching(t, srv.URL, long, long, func(context.Context, int32, string, string) (net.Conn, error) {
			return nil, &net.OpError{Op: "dial", Err: io.ErrUnexpectedEOF}
		})
		_, err := cl.post(t.Context(), "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, reasonUnreachable, "could not be reached")
		if dials.Load() != 1 {
			t.Errorf("%d dials, want 1", dials.Load())
		}
	})
}

// TestAConnectionWithNoHandshakeIsNone: a connection whose TLS handshake is
// not answered carries nothing, so the request tries another, and the failure
// says how far it came.
func TestAConnectionWithNoHandshakeIsNone(t *testing.T) {
	t.Parallel()
	silent, err := (&net.ListenConfig{}).Listen(t.Context(), "tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = silent.Close() })
	seen := &atomic.Int32{}
	srv := httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		// A request whose body breaks off is none.
		body, err := io.ReadAll(r.Body)
		if err != nil {
			return
		}
		seen.Add(1)
		_, _ = w.Write(body)
	}))
	t.Cleanup(srv.Close)
	trusts := func(cl *client) {
		transport, _ := cl.http.Transport.(*http.Transport)
		transport.TLSClientConfig.RootCAs = srv.Client().Transport.(*http.Transport).TLSClientConfig.RootCAs //nolint:forcetypeassert // httptest's own
	}
	to := silent.Addr().String()

	cl, dials := reaching(t, srv.URL, 20*time.Millisecond, long, func(ctx context.Context, nth int32, network, addr string) (net.Conn, error) {
		if nth == 1 {
			addr = to
		}
		return dialed(ctx, network, addr)
	})
	trusts(cl)
	wantAnswer(t, cl)
	if dials.Load() < 2 || seen.Load() != 1 {
		t.Errorf("%d dials and %d requests, want another dial and one request", dials.Load(), seen.Load())
	}

	none := make(chan struct{})
	cl, _ = reaching(t, srv.URL, time.Millisecond, long, func(ctx context.Context, nth int32, network, _ string) (net.Conn, error) {
		conn, err := dialed(ctx, network, to)
		if nth == 2 {
			close(none)
		}
		return conn, err
	})
	trusts(cl)
	ctx, over := context.WithCancelCause(t.Context())
	go func() {
		<-none
		over(context.DeadlineExceeded)
	}()
	_, err = cl.post(ctx, "/v1/x", "", nil, []byte("{}"))
	wantReason(t, err, reasonNoHandshake, "it was connected, and the secure connection did not come about in ")
}

// TestConnectionsThatComeTogetherCarryOneRequest: whatever comes about at the
// same moment, and just as a connection is given up, the server has each
// request whole once.
func TestConnectionsThatComeTogetherCarryOneRequest(t *testing.T) {
	t.Parallel()
	const rounds = 100
	srv, seen := counting(t)
	for round := range rounds {
		together := make(chan struct{})
		cl, _ := reaching(t, srv.URL, time.Millisecond, long, func(ctx context.Context, nth int32, network, addr string) (net.Conn, error) {
			switch {
			case round%2 == 1:
				// Each comes about as its own time is over.
				time.Sleep(time.Millisecond)
			case nth == 3:
				close(together)
			case nth < 3:
				<-together
			}
			return dialed(ctx, network, addr)
		})
		wantAnswer(t, cl)
	}
	if seen.Load() != rounds {
		t.Errorf("the server has %d requests of %d", seen.Load(), rounds)
	}
}

// TestTheConnectionsThatLostAreClosed: a process that goes on keeps none of
// them, nor one that is still on its way.
func TestTheConnectionsThatLostAreClosed(t *testing.T) {
	t.Parallel()
	opened := make(chan struct{}, 8)
	gone := make(chan struct{}, 8)
	srv := httptest.NewUnstartedServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_, _ = io.WriteString(w, `{"a":1}`)
	}))
	srv.Config.ConnState = func(_ net.Conn, state http.ConnState) {
		if state == http.StateNew {
			opened <- struct{}{}
		}
		if state == http.StateClosed {
			gone <- struct{}{}
		}
	}
	srv.Start()
	t.Cleanup(srv.Close)
	together, way := make(chan struct{}), make(chan struct{})
	cl, _ := reaching(t, srv.URL, 20*time.Millisecond, long, func(ctx context.Context, nth int32, network, addr string) (net.Conn, error) {
		switch nth {
		case 1:
			// This one never comes: only its own end ends it.
			<-ctx.Done()
			close(way)
			return nil, ctx.Err()
		case 2:
			<-together
		case 3:
			conn, err := dialed(ctx, network, addr)
			close(together)
			return conn, err
		}
		return dialed(ctx, network, addr)
	})
	wantAnswer(t, cl)
	within := time.After(long)
	for _, what := range []struct {
		name string
		is   chan struct{}
	}{{"the one on its way ended", way}, {"a connection opened", opened}, {"it closed", gone}} {
		select {
		case <-what.is:
		case <-within:
			t.Fatalf("not seen: %s", what.name)
		}
	}
	for open := len(opened) - len(gone); open > 0; open-- {
		select {
		case <-gone:
		case <-within:
			t.Fatal("a connection that lost is still open")
		}
	}
}

// TestARequestThatWasSentIsNotRepeated: the server has it, so nobody knows
// what it did with it.
func TestARequestThatWasSentIsNotRepeated(t *testing.T) {
	t.Parallel()
	const first = 20 * time.Millisecond
	seen, release := &atomic.Int32{}, make(chan struct{})
	ctx, over := context.WithCancelCause(t.Context())
	srv := httptest.NewServer(http.HandlerFunc(func(_ http.ResponseWriter, r *http.Request) {
		_, _ = io.ReadAll(r.Body)
		seen.Add(1)
		time.Sleep(3 * first)
		over(context.DeadlineExceeded)
		<-release
	}))
	t.Cleanup(srv.Close)
	t.Cleanup(func() { close(release) })
	cl, _ := reaching(t, srv.URL, first, long, func(ctx context.Context, _ int32, network, addr string) (net.Conn, error) {
		return dialed(ctx, network, addr)
	})
	_, err := cl.post(ctx, "/v1/x", "", nil, []byte("{}"))
	wantReason(t, err, reasonTimeout, "did not answer in time")
	if seen.Load() != 1 {
		t.Errorf("the server has the request %d times, want once", seen.Load())
	}
}

// TestALetterIsReadOrGivenUp: never both, whichever comes first.
func TestALetterIsReadOrGivenUp(t *testing.T) {
	t.Parallel()
	read := &letter{body: []byte("{}")}
	if text, err := io.ReadAll(read.open()); err != nil || string(text) != "{}" || !read.left() {
		t.Errorf("read: %q, %v", text, err)
	}
	if read.giveUp() || read.givenUp() {
		t.Error("one that has left was given up")
	}
	if text, err := io.ReadAll(read.open()); err != nil || string(text) != "{}" {
		t.Errorf("read again, as for another connection: %q, %v", text, err)
	}
	given := &letter{body: []byte("{}")}
	if !given.giveUp() {
		t.Error("one that is here was not given up")
	}
	if text, err := io.ReadAll(given.open()); err == nil || len(text) != 0 || given.left() {
		t.Errorf("one that was given up was read: %q, %v", text, err)
	}
}
