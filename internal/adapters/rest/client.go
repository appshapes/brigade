package rest

import (
	"bytes"
	"context"
	"crypto/tls"
	"crypto/x509"
	"errors"
	"io"
	"log/slog"
	"net"
	"net/http"
	"net/http/httptrace"
	"net/url"
	"os"
	"strings"
	"time"

	// The Mozilla root bundle, as the Supabase adapter links it: Go's darwin
	// verifier cannot reach Security.framework inside the Bash sandbox and
	// minimal Linux containers ship no CA bundle. It is consulted only when
	// the system roots are unavailable, and only because cmd/brigade sets
	// //go:debug x509usefallbackroots=1.
	_ "golang.org/x/crypto/x509roots/fallback"

	"github.com/appshapes/brigade/internal/adapterkit"
	adapterlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/buildinfo"
	"github.com/appshapes/brigade/internal/protocol"
)

// The HTTP budget: 19 s per request, 17 of them at the most until there is
// a connection. The harness gives a command 20 s in total and ends it then,
// so a request ends a second before that: the per-request deadline turns a
// hung server into `unavailable`/timeout with an envelope instead of a
// killed child. A long poll of the watch carries its own, longer deadline
// (watch.go).
const (
	requestTimeout = 19 * time.Second
	connectTimeout = 17 * time.Second
	// connectAgain is how long a connection may take before another one is
	// begun beside it (dial.go).
	connectAgain = 5 * time.Second
	// maxRequestBytes is the contract's cap on a request body (section 1).
	maxRequestBytes = 1 << 20
	// maxPushBytes is its cap on the body of a board push (section 3d): one
	// change of 1 MiB is longer as a JSON string.
	maxPushBytes = protocol.MaxBoardDocumentBytes
	// maxResponseBytes bounds what the adapter will read of an answer. A
	// receive page of 200 messages at 16 KiB each is about 3.3 MiB.
	maxResponseBytes = 8 << 20
)

// The paths of the contract's section 2, under the profile's base url.
const (
	pathTeamCreate       = "/v1/team/create"
	pathTeamJoin         = "/v1/team/join"
	pathTeamLeave        = "/v1/team/leave"
	pathTeamMembers      = "/v1/team/members"
	pathTeamRotateSecret = "/v1/team/rotate-secret" //nolint:gosec // G101: a path, not a credential
	pathTeamRevokeMember = "/v1/team/revoke-member"
	pathTeamTransfer     = "/v1/team/transfer"
	pathTeamTakeIn       = "/v1/team/take-in"
	pathTeamOpenMove     = "/v1/team/open-move"
	pathTeamCloseMove    = "/v1/team/close-move"
	pathTeamMove         = "/v1/team/move"
	pathTeamMoved        = "/v1/team/moved"
	pathSessionRegister  = "/v1/session/register"
	pathSessionHeartbeat = "/v1/session/heartbeat"
	pathSessionList      = "/v1/session/list"
	pathSessionClose     = "/v1/session/close"
	pathMessageSend      = "/v1/message/send"
	pathMessageReceive   = "/v1/message/receive"
	pathMessageAck       = "/v1/message/ack"
	pathCredentialRevoke = "/v1/credential/revoke" //nolint:gosec // G101: a path, not a credential
	pathBoardPush        = "/v1/board/push"
	pathBoardChanges     = "/v1/board/changes"
	pathBoardPeople      = "/v1/board/people"
	pathBoardConfirm     = "/v1/board/confirm"
	pathBoardJoin        = "/v1/board/join"
	pathBoardPart        = "/v1/board/part"
	pathBoardOwner       = "/v1/board/owner"
	pathBoardName        = "/v1/board/name"
	pathBoardDescribe    = "/v1/board/describe"
	pathBoardOpen        = "/v1/board/open"
	pathBoardInvite      = "/v1/board/invite"
	pathBoardWithdraw    = "/v1/board/withdraw"
	pathBoardRemove      = "/v1/board/remove"
	pathFilePush         = "/v1/file/push"
	pathFileRead         = "/v1/file/read"
	pathFileMissing      = "/v1/file/missing"
	pathInfo             = "/v1/info"
)

// createTokenHeader carries the operator's creation token on
// /v1/team/create and /v1/team/take-in when the server requires one (the
// contract's section 3).
const createTokenHeader = "Brigade-Create-Token" //nolint:gosec // G101: a header name, not a credential

// offlineVar is the test-only switch the Supabase adapter also honours:
// with BRIGADE_TEST_OFFLINE=1 in the environment every dial fails loudly,
// which is how C-01 and C-07 prove that `describe` never touches the
// network.
const offlineVar = "BRIGADE_TEST_OFFLINE"

// errOffline is the dial failure under BRIGADE_TEST_OFFLINE=1.
var errOffline = errors.New("network dial refused: BRIGADE_TEST_OFFLINE is set")

// errPinnedCertificate is the handshake failure of a server that did not
// present the pinned certificate.
var errPinnedCertificate = errors.New("the server's certificate is not the pinned one")

// A client is the adapter's one HTTP client for one server: the proxy and
// CA configuration of the environment it was built from, and no redirects.
type client struct {
	http    *http.Client
	baseURL string
	log     *slog.Logger
	offline bool
}

// newClient builds the client for a profile's server. baseURL is the base
// url as `profile init` stored it (checkBackendURL), and pin the profile's
// certificate pin or "". Nothing here dials: construction is safe for
// `describe`.
//
// The client has no timeout of its own: every request carries a context
// with a deadline, because a long poll must outlive the 19 s every other
// request gets. It follows no redirect: a 3xx is an answer that is not an
// envelope, and a server that moved says so to its operator, not by
// sending the credential to another origin.
func newClient(baseURL, pin string, environ []string, log *slog.Logger) (*client, error) {
	transport, _, err := newTransport(environ, pin)
	if err != nil {
		return nil, err
	}
	leaveProxyTLS(transport, baseURL)
	return &client{
		http: &http.Client{
			Transport:     transport,
			CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
		},
		baseURL: strings.TrimRight(baseURL, "/"),
		log:     log,
		offline: adapterkit.Getenv(environ, offlineVar) != "",
	}, nil
}

// newTransport is the one place the network is configured: the proxy from
// the environment (how a sandboxed `brigade send` reaches the server),
// SSL_CERT_FILE and SSL_CERT_DIR honoured when set, the connect budget,
// and the BRIGADE_TEST_OFFLINE dialer that fails every connection loudly.
//
// With a pin, the server is trusted by its own certificate and by nothing
// else: the certificate it presents must be the pinned one, byte for byte,
// and no authority, name or date is consulted, as for an SSH host key. That
// is what lets an operator serve a certificate nobody signed. The pin is
// checked on every connection, a resumed one included, and through a proxy
// it is still the server's certificate that is compared: the proxy only
// carries the bytes.
func newTransport(environ []string, pin string) (*http.Transport, *dialer, error) {
	tlsConfig := &tls.Config{MinVersion: tls.VersionTLS12}
	if pin != "" {
		// The usual verification is replaced, not removed: VerifyConnection
		// runs on every handshake and refuses any certificate but the pinned
		// one.
		tlsConfig.InsecureSkipVerify = true //nolint:gosec // G402: verified by the pinned fingerprint, in VerifyConnection below
		tlsConfig.VerifyConnection = func(state tls.ConnectionState) error {
			if len(state.PeerCertificates) == 0 ||
				!adapterkit.SameCertificatePin(adapterkit.CertificateFingerprint(state.PeerCertificates[0].Raw), pin) {
				return errPinnedCertificate
			}
			return nil
		}
	} else if pool, ok, err := rootPool(environ); err != nil {
		return nil, nil, err
	} else if ok {
		tlsConfig.RootCAs = pool
	}
	network := &net.Dialer{KeepAlive: 30 * time.Second}
	offline := adapterkit.Getenv(environ, offlineVar) != ""
	dials := &dialer{
		again: connectAgain,
		whole: connectTimeout,
		connect: func(ctx context.Context, kind, addr string) (net.Conn, error) {
			if offline {
				return nil, errOffline
			}
			return network.DialContext(ctx, kind, addr)
		},
		tls: tlsConfig,
	}
	return &http.Transport{
		// The process environment IS the environment the harness built from
		// scratch (PATH, HOME, the proxy variables and little else), so the
		// standard resolver reads exactly the variables 4.1 allows. It also
		// honours NO_PROXY and never proxies loopback.
		Proxy:          http.ProxyFromEnvironment,
		DialContext:    dials.dial,
		DialTLSContext: dials.dialTLS,
		// Behind a proxy the handshake is the transport's own.
		TLSClientConfig:       tlsConfig.Clone(),
		TLSHandshakeTimeout:   connectTimeout,
		ForceAttemptHTTP2:     true,
		ExpectContinueTimeout: time.Second,
		// A server may close a connection that has been idle for a minute, and
		// brigade-server does. Given up before that, none is closed under a
		// request that is on its way.
		IdleConnTimeout: 50 * time.Second,
		MaxIdleConns:    4,
	}, dials, nil
}

// leaveProxyTLS leaves the handshakes to http.Transport where a proxy stands
// before the server: it would have dialTLS connect to a proxy of https too,
// and such a one must not be offered HTTP/2, because a CONNECT is HTTP/1.1.
func leaveProxyTLS(transport *http.Transport, baseURL string) {
	server, err := url.Parse(baseURL)
	if err != nil {
		return
	}
	if proxy, err := transport.Proxy(&http.Request{URL: server}); err != nil || proxy != nil {
		transport.DialTLSContext = nil
	}
}

// rootPool builds the CA pool when SSL_CERT_FILE or SSL_CERT_DIR is set:
// the system roots (or the embedded fallback when they cannot be loaded)
// plus every PEM certificate named, so a private CA keeps working. Without
// either variable the verifier's own default applies.
func rootPool(environ []string) (*x509.CertPool, bool, error) {
	file := adapterkit.Getenv(environ, "SSL_CERT_FILE")
	dir := adapterkit.Getenv(environ, "SSL_CERT_DIR")
	if file == "" && dir == "" {
		return nil, false, nil
	}
	pool, err := x509.SystemCertPool()
	if err != nil || pool == nil {
		pool = x509.NewCertPool()
	}
	if file != "" {
		pem, rerr := os.ReadFile(file)
		if rerr != nil {
			return nil, false, errConfig("SSL_CERT_FILE could not be read", "ssl_cert_file")
		}
		if !pool.AppendCertsFromPEM(pem) {
			return nil, false, errConfig("SSL_CERT_FILE holds no PEM certificate", "ssl_cert_file")
		}
	}
	if dir != "" {
		entries, rerr := os.ReadDir(dir)
		if rerr != nil {
			return nil, false, errConfig("SSL_CERT_DIR could not be read", "ssl_cert_dir")
		}
		for _, entry := range entries {
			if entry.IsDir() {
				continue
			}
			if pem, rerr := os.ReadFile(dir + string(os.PathSeparator) + entry.Name()); rerr == nil {
				pool.AppendCertsFromPEM(pem)
			}
		}
	}
	return pool, true, nil
}

// userAgent identifies the adapter build to the server.
func userAgent() string {
	return progName + "/" + buildinfo.String()
}

// A response is one HTTP answer: the status and the body, read in full up
// to maxResponseBytes.
type response struct {
	status int
	body   []byte
}

// post performs one POST of the contract's section 1: a JSON body, the
// credential as a bearer token when the adapter holds one, and the
// caller's extra headers. A failed exchange (not an HTTP error status) is
// returned as the `unavailable` of mapTransportError; the raw error is
// logged at debug through the redactor. Neither the body nor a header is
// ever logged.
func (cl *client) post(ctx context.Context, path, bearer string, headers map[string]string, body []byte) (*response, error) {
	if cl.offline {
		cl.log.Debug("dial refused", slog.String("reason", reasonOffline), slog.String("path", path))
		return nil, mapTransportError(errOffline)
	}
	way := &wayTo{began: time.Now()}
	ctx = httptrace.WithClientTrace(ctx, way.trace())
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, cl.baseURL+path, bytes.NewReader(body))
	if err != nil {
		return nil, errInternal("the request could not be built")
	}
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("Accept", "application/json")
	req.Header.Set("User-Agent", userAgent())
	if bearer != "" {
		req.Header.Set("Authorization", "Bearer "+bearer)
	}
	for k, v := range headers {
		req.Header.Set(k, v)
	}
	started := time.Now()
	resp, err := cl.http.Do(req)
	if err != nil {
		err = way.failure(err)
		cl.log.Debug("request failed", slog.String("path", path), slog.Duration("took", time.Since(started)), adapterlog.Err(err))
		return nil, mapTransportError(err)
	}
	defer func() { _ = resp.Body.Close() }()
	data, err := io.ReadAll(io.LimitReader(resp.Body, maxResponseBytes+1))
	if err != nil {
		cl.log.Debug("response read failed", slog.String("path", path), adapterlog.Err(err))
		return nil, mapTransportError(err)
	}
	cl.log.Debug("request answered", slog.String("path", path), slog.Int("status", resp.StatusCode),
		slog.Int("bytes", len(data)), slog.Duration("took", time.Since(started)))
	if len(data) > maxResponseBytes {
		return nil, nonEnvelope(resp.StatusCode)
	}
	return &response{status: resp.StatusCode, body: data}, nil
}
