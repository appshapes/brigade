package rest

import (
	"context"
	"crypto/x509"
	"errors"
	"io"
	"log"
	"log/slog"
	"net"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
)

// long is the bound of what is to come: it catches a hang.
const long = time.Minute

// soon is a pause after which another connection is begun. No test needs it
// to be long enough for anything.
const soon = time.Millisecond

type connect = func(ctx context.Context, nth int32) (net.Conn, error)

// dialing is a client of base with its own bounds for a connection, whose
// connections are made by one, which is told the how-manieth it makes.
func dialing(t *testing.T, base string, again, whole time.Duration, one connect) (*client, *dialer, *atomic.Int32) {
	t.Helper()
	transport, dials, err := newTransport(nil, "")
	if err != nil {
		t.Fatal(err)
	}
	made := &atomic.Int32{}
	dials.again, dials.whole = again, whole
	dials.connect = func(ctx context.Context, _, _ string) (net.Conn, error) { return one(ctx, made.Add(1)) }
	t.Cleanup(transport.CloseIdleConnections)
	return &client{http: &http.Client{Transport: transport}, baseURL: base, log: slog.New(slog.DiscardHandler)}, dials, made
}

// A wire is a listener whose connections lie in memory. A connection of the
// system's that is closed keeps its port for half a minute, and these tests
// make enough of them to leave a machine with none for anybody else.
type wire struct {
	ends chan net.Conn
	gone chan struct{}
	once sync.Once
	made atomic.Int32
}

func newWire() *wire { return &wire{ends: make(chan net.Conn), gone: make(chan struct{})} }

func (w *wire) Accept() (net.Conn, error) {
	select {
	case conn := <-w.ends:
		return conn, nil
	case <-w.gone:
		return nil, net.ErrClosed
	}
}

func (w *wire) Close() error {
	w.once.Do(func() { close(w.gone) })
	return nil
}

func (w *wire) Addr() net.Addr { return &net.TCPAddr{IP: net.IPv4(127, 0, 0, 1), Port: 1} }

// connect is a connection to whoever accepts at the other end.
func (w *wire) connect(ctx context.Context) (net.Conn, error) {
	near, far := net.Pipe()
	select {
	case w.ends <- &numbered{Conn: far, n: int(w.made.Add(1))}:
		return near, nil
	case <-ctx.Done():
		return nil, ctx.Err()
	case <-w.gone:
		return nil, errors.New("connect: connection refused")
	}
}

// A numbered is the server's end of a wire's connection, which tells one from
// another by its address.
type numbered struct {
	net.Conn

	n int
}

func (c *numbered) RemoteAddr() net.Addr { return &net.TCPAddr{IP: net.IPv4(127, 0, 0, 1), Port: c.n} }

// serving is a server at the end of a wire. start is the server's Start or
// its StartTLS.
func serving(t *testing.T, handler http.Handler, start func(*httptest.Server)) (*httptest.Server, *wire) {
	t.Helper()
	srv, w := httptest.NewUnstartedServer(handler), newWire()
	_ = srv.Listener.Close()
	srv.Listener = w
	start(srv)
	t.Cleanup(srv.Close)
	return srv, w
}

// silent is a connection that does not come about before it is given up.
func silent(ctx context.Context) (net.Conn, error) {
	<-ctx.Done()
	return nil, ctx.Err()
}

// echo answers with the body it was sent, and counts.
func echo(seen *atomic.Int32) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		seen.Add(1)
		body, _ := io.ReadAll(r.Body)
		_, _ = w.Write(body)
	})
}

func counting(t *testing.T) (base string, w *wire, seen *atomic.Int32) {
	t.Helper()
	seen = &atomic.Int32{}
	srv, w := serving(t, echo(seen), (*httptest.Server).Start)
	return srv.URL, w, seen
}

// deaf is a wire whose other end takes connections and answers nothing. heard
// is closed with the first byte that one of them brings.
func deaf(t *testing.T) (w *wire, heard chan struct{}) {
	t.Helper()
	w, heard = newWire(), make(chan struct{})
	t.Cleanup(func() { _ = w.Close() })
	var once sync.Once
	go func() {
		for {
			conn, err := w.Accept()
			if err != nil {
				return
			}
			go func() {
				if n, _ := conn.Read(make([]byte, 1)); n == 1 {
					once.Do(func() { close(heard) })
				}
			}()
		}
	}()
	return w, heard
}

// An overOnce is a context whose time is over once that has happened. It is
// over as one with a deadline is, whoever asks it why.
type overOnce struct {
	context.Context //nolint:containedctx // it is one

	that <-chan struct{}
}

func (o overOnce) Done() <-chan struct{} { return o.that }

func (o overOnce) Err() error {
	select {
	case <-o.that:
		return context.DeadlineExceeded
	default:
		return nil
	}
}

// trust has the server's certificate be one the client takes.
func trust(dials *dialer, srv *httptest.Server) {
	dials.tls.RootCAs = x509.NewCertPool()
	dials.tls.RootCAs.AddCert(srv.Certificate())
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

func wantSeen(t *testing.T, seen *atomic.Int32, want int32) {
	t.Helper()
	if n := seen.Load(); n != want {
		t.Errorf("the server has %d requests, want %d", n, want)
	}
}

// TestAConnectionThatDoesNotComeIsNotTheOnlyOne is work item 801: a network
// that is silent for some seconds loses no request that begins in them.
func TestAConnectionThatDoesNotComeIsNotTheOnlyOne(t *testing.T) {
	t.Parallel()
	t.Run("a later one comes about", func(t *testing.T) {
		t.Parallel()
		base, w, seen := counting(t)
		cl, _, _ := dialing(t, base, soon, long, func(ctx context.Context, nth int32) (net.Conn, error) {
			if nth <= 2 {
				return silent(ctx)
			}
			return w.connect(ctx)
		})
		wantAnswer(t, cl)
		wantSeen(t, seen, 1)
	})
	t.Run("the first one comes about after all", func(t *testing.T) {
		t.Parallel()
		base, w, seen := counting(t)
		second := make(chan struct{})
		cl, _, _ := dialing(t, base, soon, long, func(ctx context.Context, nth int32) (net.Conn, error) {
			if nth == 1 {
				<-second
				return w.connect(ctx)
			}
			if nth == 2 {
				close(second)
			}
			return silent(ctx)
		})
		wantAnswer(t, cl)
		wantSeen(t, seen, 1)
	})
	t.Run("the first one comes about after a later one failed", func(t *testing.T) {
		t.Parallel()
		base, w, seen := counting(t)
		third := make(chan struct{})
		cl, _, _ := dialing(t, base, soon, long, func(ctx context.Context, nth int32) (net.Conn, error) {
			switch nth {
			case 1:
				<-third
				return w.connect(ctx)
			case 2:
				return nil, errors.New("connect: no route to host")
			case 3:
				close(third)
			}
			return silent(ctx)
		})
		wantAnswer(t, cl)
		wantSeen(t, seen, 1)
	})
	t.Run("none does", func(t *testing.T) {
		t.Parallel()
		base, _, seen := counting(t)
		cl, _, _ := dialing(t, base, soon, 20*soon, func(ctx context.Context, _ int32) (net.Conn, error) { return silent(ctx) })
		_, err := cl.post(t.Context(), "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, protocol.ReasonNoConnection, "could not reach the server: no connection in ")
		wantSeen(t, seen, 0)
	})
	t.Run("the caller has less time", func(t *testing.T) {
		t.Parallel()
		base, _, _ := counting(t)
		cl, _, _ := dialing(t, base, long, long, func(ctx context.Context, _ int32) (net.Conn, error) { return silent(ctx) })
		ctx, cancel := context.WithTimeout(t.Context(), 5*time.Millisecond)
		defer cancel()
		_, err := cl.post(ctx, "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, protocol.ReasonNoConnection, "no connection in ")
	})
	t.Run("the only one is refused, which is said at once", func(t *testing.T) {
		t.Parallel()
		base, _, _ := counting(t)
		cl, _, made := dialing(t, base, long, long, func(context.Context, int32) (net.Conn, error) {
			return nil, errors.New("connect: connection refused")
		})
		_, err := cl.post(t.Context(), "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, reasonUnreachable, "could not be reached")
		if n := made.Load(); n != 1 {
			t.Errorf("%d connections were begun, want 1", n)
		}
	})
}

// TestAConnectionWithNoHandshakeIsNone: a connection whose TLS handshake is
// not answered carries nothing, so another is begun, and the failure says how
// far it came.
func TestAConnectionWithNoHandshakeIsNone(t *testing.T) {
	t.Parallel()
	for _, proto := range []string{"HTTP/1.1", "HTTP/2.0"} {
		t.Run("another one has its handshake, "+proto, func(t *testing.T) {
			t.Parallel()
			seen, spoke := &atomic.Int32{}, atomic.Value{}
			handler := echo(seen)
			srv, w := serving(t, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
				spoke.Store(r.Proto)
				handler.ServeHTTP(w, r)
			}), func(srv *httptest.Server) {
				srv.EnableHTTP2 = proto == "HTTP/2.0"
				srv.StartTLS()
			})
			mute, _ := deaf(t)
			cl, dials, _ := dialing(t, srv.URL, soon, long, func(ctx context.Context, nth int32) (net.Conn, error) {
				if nth == 1 {
					return mute.connect(ctx)
				}
				return w.connect(ctx)
			})
			trust(dials, srv)
			wantAnswer(t, cl)
			wantSeen(t, seen, 1)
			if spoke.Load() != proto {
				t.Errorf("the request came by %v, want %s", spoke.Load(), proto)
			}
		})
	}
	t.Run("none has", func(t *testing.T) {
		t.Parallel()
		w, heard := deaf(t)
		cl, _, _ := dialing(t, "https://brigade.example.com", soon, long, func(ctx context.Context, _ int32) (net.Conn, error) { return w.connect(ctx) })
		_, err := cl.post(overOnce{t.Context(), heard}, "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, protocol.ReasonNoHandshake, "it was connected, and the secure connection did not come about in ")
	})
	t.Run("a certificate nobody trusts is said at once", func(t *testing.T) {
		t.Parallel()
		srv, w := serving(t, echo(&atomic.Int32{}), (*httptest.Server).StartTLS)
		cl, _, _ := dialing(t, srv.URL, soon, long, func(ctx context.Context, nth int32) (net.Conn, error) {
			if nth == 1 {
				return silent(ctx)
			}
			return w.connect(ctx)
		})
		_, err := cl.post(t.Context(), "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, reasonTLS, "")
	})
	t.Run("a proxy that does not answer is no connection", func(t *testing.T) {
		t.Parallel()
		w, heard := deaf(t)
		cl, _, _ := dialing(t, "https://brigade.example.com", soon, long, func(ctx context.Context, _ int32) (net.Conn, error) { return w.connect(ctx) })
		transport, _ := cl.http.Transport.(*http.Transport)
		transport.Proxy = http.ProxyURL(&url.URL{Scheme: "http", Host: "proxy.example.com:3128"})
		leaveProxyTLS(transport, cl.baseURL)
		_, err := cl.post(overOnce{t.Context(), heard}, "/v1/x", "", nil, []byte("{}"))
		wantReason(t, err, protocol.ReasonNoConnection, "no connection in ")
	})
}

// TestAProxyIsOfferedNoHTTP2: http.Transport writes its CONNECT as HTTP/1.1,
// whatever the proxy's handshake agreed on.
func TestAProxyIsOfferedNoHTTP2(t *testing.T) {
	t.Parallel()
	asked := make(chan string, 1)
	proxy, w := serving(t, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		asked <- r.Method + " " + r.Host + " " + r.Proto
		w.WriteHeader(http.StatusBadGateway)
	}), func(srv *httptest.Server) {
		srv.EnableHTTP2 = true
		srv.StartTLS()
	})
	cl, _, _ := dialing(t, "https://brigade.example.com", long, long, func(ctx context.Context, _ int32) (net.Conn, error) { return w.connect(ctx) })
	transport, _ := cl.http.Transport.(*http.Transport)
	transport.Proxy = http.ProxyURL(&url.URL{Scheme: "https", Host: "example.com:3128"})
	transport.TLSClientConfig.RootCAs = x509.NewCertPool()
	transport.TLSClientConfig.RootCAs.AddCert(proxy.Certificate())
	leaveProxyTLS(transport, cl.baseURL)
	_, err := cl.post(t.Context(), "/v1/x", "", nil, []byte("{}"))
	wantReason(t, err, reasonUnreachable, "")
	select {
	case got := <-asked:
		if got != "CONNECT brigade.example.com:443 HTTP/1.1" {
			t.Errorf("the proxy was asked %q", got)
		}
	default:
		t.Error("the proxy was asked nothing")
	}
}

// A counted is a connection that says when it is closed.
type counted struct {
	net.Conn
	once   sync.Once
	closed *atomic.Int32
}

func (c *counted) Close() error {
	c.once.Do(func() { c.closed.Add(1) })
	return c.Conn.Close()
}

// TestOneConnectionIsKeptOfThoseThatCome: of several that come together one
// carries the request, once, and is there for the next one. The others are
// closed, and so is what is still on its way.
func TestOneConnectionIsKeptOfThoseThatCome(t *testing.T) {
	t.Parallel()
	seen := &atomic.Int32{}
	from := make(chan string, 2)
	handler := echo(seen)
	srv, w := serving(t, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		from <- r.RemoteAddr
		handler.ServeHTTP(w, r)
	}), func(srv *httptest.Server) {
		// Over HTTP/1.1 the transport itself drops a connection whose request
		// was slow to be written, on a machine that is slow.
		srv.EnableHTTP2 = true
		srv.Config.ErrorLog = log.New(io.Discard, "", 0)
		srv.StartTLS()
	})
	const rounds = 100
	for range rounds {
		var ended, came, closed atomic.Int32
		together := make(chan struct{})
		cl, dials, made := dialing(t, srv.URL, soon, long, func(ctx context.Context, nth int32) (net.Conn, error) {
			defer ended.Add(1)
			if nth == 1 {
				return silent(ctx)
			}
			if nth == 4 {
				close(together)
			}
			<-together
			conn, err := w.connect(ctx)
			if err != nil {
				return nil, err
			}
			came.Add(1)
			return &counted{Conn: conn, closed: &closed}, nil
		})
		trust(dials, srv)
		wantAnswer(t, cl)
		testutil.Await(t, long, soon, "one connection is left", func() bool {
			return ended.Load() == made.Load() && came.Load()-closed.Load() == 1
		}, func() string { return "" })
		wantAnswer(t, cl)
		if first, next := <-from, <-from; first != next {
			t.Error("the next request came by another connection")
		}
	}
	wantSeen(t, seen, 2*rounds)
}

// TestARequestThatWasSentIsNotRepeated: the server has it, so nobody knows
// what it did with it.
func TestARequestThatWasSentIsNotRepeated(t *testing.T) {
	t.Parallel()
	seen, has, release := &atomic.Int32{}, make(chan struct{}), make(chan struct{})
	srv, w := serving(t, http.HandlerFunc(func(_ http.ResponseWriter, r *http.Request) {
		_, _ = io.ReadAll(r.Body)
		if seen.Add(1) == 1 {
			time.Sleep(50 * soon)
			close(has)
		}
		<-release
	}), (*httptest.Server).Start)
	t.Cleanup(func() { close(release) })
	cl, _, _ := dialing(t, srv.URL, soon, long, func(ctx context.Context, _ int32) (net.Conn, error) { return w.connect(ctx) })
	_, err := cl.post(overOnce{t.Context(), has}, "/v1/x", "", nil, []byte("{}"))
	wantReason(t, err, reasonTimeout, "did not answer in time")
	wantSeen(t, seen, 1)
}

// TestAKeptConnectionThatIsGoneIsNone: http.Transport goes for another one
// by itself then, and what the request waits for is that.
func TestAKeptConnectionThatIsGoneIsNone(t *testing.T) {
	t.Parallel()
	way := &wayTo{began: time.Now()}
	hooks := way.trace()
	hooks.GetConn("")
	hooks.TLSHandshakeStart()
	hooks.GotConn(struct {
		Conn     net.Conn
		Reused   bool
		WasIdle  bool
		IdleTime time.Duration
	}{Reused: true})
	wantReason(t, mapTransportError(way.failure(context.DeadlineExceeded)), reasonTimeout, "")
	hooks.GetConn("")
	wantReason(t, way.failure(context.DeadlineExceeded), protocol.ReasonNoConnection, "no connection in ")
	if err := way.failure(io.EOF); !errors.Is(err, io.EOF) {
		t.Errorf("what is no lack of time became %v", err)
	}
}
