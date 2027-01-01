package rest

import (
	"context"
	"crypto/tls"
	"errors"
	"net"
	"net/http/httptrace"
	"strconv"
	"sync/atomic"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// A dialer makes the client's connections. While one does not come about it
// begins another each `again`, beside those before, until `whole` is over: a
// network that goes silent for some seconds now and then answers a new
// connection sooner than an old one, which asks ever less often. The first
// that is there is taken and the others are closed.
//
// A connection carries nothing of a request until it is taken, so this is
// safe for a request of any kind, and none is ever sent twice.
type dialer struct {
	again, whole time.Duration
	// connect makes one connection, without its TLS.
	connect func(ctx context.Context, network, addr string) (net.Conn, error)
	tls     *tls.Config
}

// dial makes a connection without TLS: to a server on this machine, and to a
// proxy, behind which http.Transport does the rest.
func (d *dialer) dial(ctx context.Context, network, addr string) (net.Conn, error) {
	return d.race(ctx, func(ctx context.Context) (net.Conn, error) { return d.connect(ctx, network, addr) })
}

// dialTLS makes a connection with its handshake done. One whose handshake is
// not answered has not come about, and another is begun beside it too.
func (d *dialer) dialTLS(ctx context.Context, network, addr string) (net.Conn, error) {
	cfg := d.tls.Clone()
	if cfg.ServerName == "" {
		host, _, err := net.SplitHostPort(addr)
		if err != nil {
			return nil, err
		}
		cfg.ServerName = host
	}
	// http.Transport names these by itself only where it does the handshake.
	cfg.NextProtos = []string{"h2", "http/1.1"}
	return d.race(ctx, func(ctx context.Context) (net.Conn, error) {
		plain, err := d.connect(ctx, network, addr)
		if err != nil {
			return nil, err
		}
		if trace := httptrace.ContextClientTrace(ctx); trace != nil && trace.TLSHandshakeStart != nil {
			trace.TLSHandshakeStart()
		}
		conn := tls.Client(plain, cfg)
		if err := conn.HandshakeContext(ctx); err != nil {
			_ = plain.Close()
			return nil, err
		}
		return conn, nil
	})
}

// race is the first connection of those it begins. One that fails leaves the
// others going, and ends them only when it is the last, or when the server
// answered and its certificate is not to be trusted.
func (d *dialer) race(ctx context.Context, one func(context.Context) (net.Conn, error)) (net.Conn, error) {
	ctx, cancel := context.WithTimeout(ctx, d.whole)
	defer cancel()
	type end struct {
		conn net.Conn
		err  error
	}
	ends, going := make(chan end), 0
	begin := func() {
		going++
		go func() {
			conn, err := one(ctx)
			select {
			case ends <- end{conn, err}:
			case <-ctx.Done():
				if err == nil {
					_ = conn.Close()
				}
			}
		}()
	}
	begin()
	again := time.NewTicker(d.again)
	defer again.Stop()
	for {
		select {
		case e := <-ends:
			going--
			if e.err == nil || going == 0 || isDistrust(e.err) {
				return e.conn, e.err
			}
		case <-again.C:
			begin()
		case <-ctx.Done():
			return nil, ctx.Err()
		}
	}
}

// isDistrust reports whether a handshake was answered with something that a
// new connection would be answered with too.
func isDistrust(err error) bool {
	reason := mapTransportError(err).Details["reason"]
	return reason == reasonTLS || reason == reasonCertificateMismatch
}

// A wayTo is how far one request got before it had a connection. A kept
// connection that turns out closed puts it back to the start, when
// http.Transport goes for another.
type wayTo struct {
	// since is when the request began to wait for the connection it has not
	// got, as nanoseconds after began, or hasConnection.
	since       atomic.Int64
	handshaking atomic.Bool
	began       time.Time
}

const hasConnection = -1

func (w *wayTo) trace() *httptrace.ClientTrace {
	return &httptrace.ClientTrace{
		GetConn: func(string) {
			w.handshaking.Store(false)
			w.since.Store(int64(time.Since(w.began)))
		},
		TLSHandshakeStart: func() { w.handshaking.Store(true) },
		TLSHandshakeDone: func(_ tls.ConnectionState, err error) {
			// A proxy's own: the way to the server is still to come.
			if err == nil {
				w.handshaking.Store(false)
			}
		},
		GotConn: func(httptrace.GotConnInfo) { w.since.Store(hasConnection) },
	}
}

// failure is err, or, where the time ran out while the request had no
// connection, what says that it never left and why.
func (w *wayTo) failure(err error) error {
	since := w.since.Load()
	var netErr net.Error
	if since == hasConnection || (!errors.Is(err, context.DeadlineExceeded) && (!errors.As(err, &netErr) || !netErr.Timeout())) {
		return err
	}
	within := strconv.Itoa(int((time.Since(w.began)-time.Duration(since)).Round(time.Second)/time.Second)) + " s"
	if w.handshaking.Load() {
		return errUnavailable("could not reach the server: it was connected, and the secure connection did not come about in "+within, protocol.ReasonNoHandshake)
	}
	return errUnavailable("could not reach the server: no connection in "+within, protocol.ReasonNoConnection)
}
