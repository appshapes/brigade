package rest

import (
	"context"
	"errors"
	"io"
	"net"
	"net/http"
	"net/http/httptrace"
	"strconv"
	"sync/atomic"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// errGivenUp ends the wait for a connection that did not come in its time.
var errGivenUp = errors.New("no connection in the time for one")

// reach sends one request. While it has no connection it begins another one
// each cl.again, beside those before, until cl.whole is over: a network that
// goes silent for some seconds now and then answers a new connection sooner
// than an old one, which asks ever less often. Whichever is there first
// carries the request, because http.Transport goes on with a dial whose
// request was given up and gives its connection to the one that waits. The
// others are closed with the answer.
//
// A request is begun again only when it was given up before it had a
// connection, and its body can no longer be read then (letter). Where the
// connection comes at that very moment, its headers may still go out, and a
// server does nothing with a request whose body breaks off. So this is safe
// for a request of any kind, and one that was sent and is not answered is
// never repeated.
func (cl *client) reach(ctx context.Context, path string, header http.Header, body []byte) (*http.Response, error) {
	began, connected := time.Now(), &atomic.Bool{}
	ctx = httptrace.WithClientTrace(ctx, &httptrace.ClientTrace{
		ConnectDone: func(_, _ string, err error) {
			if err == nil {
				connected.Store(true)
			}
		},
	})
	for begun := 1; ; begun++ {
		resp, one, err := cl.once(ctx, min(cl.again, cl.whole-time.Since(began)), path, header, body)
		if err == nil {
			if begun > 1 {
				resp.Body = &answer{ReadCloser: resp.Body, done: cl.http.CloseIdleConnections}
			}
			return resp, nil
		}
		if one.givenUp() && ctx.Err() == nil && time.Since(began) < cl.whole {
			cl.log.Debug("no connection yet, beginning another")
			continue
		}
		if begun > 1 {
			cl.http.CloseIdleConnections()
		}
		if !one.left() && isTimeout(err) {
			return nil, errUnreached(connected.Load(), time.Since(began))
		}
		return nil, err
	}
}

// once sends the request, and gives it up when it has no connection within
// limit.
func (cl *client) once(ctx context.Context, limit time.Duration, path string, header http.Header, body []byte) (*http.Response, *letter, error) {
	ctx, cancel := context.WithCancelCause(ctx)
	one := &letter{body: body}
	ctx = httptrace.WithClientTrace(ctx, &httptrace.ClientTrace{
		GotConn: func(httptrace.GotConnInfo) { one.leave() },
	})
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, cl.baseURL+path, one.open())
	if err != nil {
		cancel(nil)
		return nil, one, errInternal("the request could not be built")
	}
	req.Header = header.Clone()
	req.ContentLength = int64(len(body))
	req.GetBody = func() (io.ReadCloser, error) { return one.open(), nil }
	waits := time.AfterFunc(limit, func() {
		if one.giveUp() {
			cancel(errGivenUp)
		}
	})
	defer waits.Stop()
	resp, err := cl.http.Do(req)
	if err != nil {
		cancel(nil)
		return nil, one, err
	}
	// The context lives as long as the answer is read.
	resp.Body = &answer{ReadCloser: resp.Body, done: func() { cancel(nil) }}
	return resp, one, nil
}

// answer is a response body with what is to be done once it is closed.
type answer struct {
	io.ReadCloser
	done func()
}

func (a *answer) Close() error {
	defer a.done()
	return a.ReadCloser.Close()
}

// A letter is the body of one request. It has left once there is a connection
// for it, or it is given up, and then it can be read no more: never both.
type letter struct {
	body  []byte
	state atomic.Int32
}

const (
	letterHere int32 = iota
	letterLeft
	letterGivenUp
)

func (l *letter) leave()        { l.state.CompareAndSwap(letterHere, letterLeft) }
func (l *letter) giveUp() bool  { return l.state.CompareAndSwap(letterHere, letterGivenUp) }
func (l *letter) givenUp() bool { return l.state.Load() == letterGivenUp }
func (l *letter) left() bool    { return l.state.Load() == letterLeft }

// open is a reader from the letter's beginning: http.Transport asks for
// another one when a connection that was kept closed under the request.
func (l *letter) open() io.ReadCloser { return &letterReader{letter: l} }

type letterReader struct {
	letter *letter
	at     int
}

func (r *letterReader) Read(into []byte) (int, error) {
	if r.letter.leave(); r.letter.givenUp() {
		return 0, errGivenUp
	}
	if r.at == len(r.letter.body) {
		return 0, io.EOF
	}
	n := copy(into, r.letter.body[r.at:])
	r.at += n
	return n, nil
}

func (r *letterReader) Close() error { return nil }

func isTimeout(err error) bool {
	var netErr net.Error
	return errors.Is(err, errGivenUp) || errors.Is(err, context.DeadlineExceeded) || (errors.As(err, &netErr) && netErr.Timeout())
}

// errUnreached is a request that never left, in the time that it had.
func errUnreached(connected bool, after time.Duration) *protocol.Error {
	within := strconv.Itoa(int(after.Round(time.Second)/time.Second)) + " s"
	if connected {
		return errUnavailable("could not reach the server: it was connected, and the secure connection did not come about in "+within, reasonNoHandshake)
	}
	return errUnavailable("could not reach the server: no connection in "+within, reasonNoConnection)
}
