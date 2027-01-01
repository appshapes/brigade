package webhook

import (
	"context"
	"encoding/json/v2"
	"errors"
	"io"
	"log/slog"
	"mime"
	"net/http"
	"sync"
	"time"

	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/protocol"
)

// Inbound paths.
const (
	PathMessages = "/v1/messages"
	PathSessions = "/v1/sessions"
	PathHealth   = "/healthz"
)

const (
	inboundTimeout = 30 * limits.Times * time.Second
	// replyRosterWait is how long a `reply_to`-only request waits for the
	// roster, which it reads for the answer's `waiting` alone: the send
	// that follows keeps the rest of inboundTimeout whatever the roster
	// does.
	replyRosterWait = 5 * limits.Times * time.Second
	// DefaultInboundPerMinute bounds accepted POSTs, all callers together.
	DefaultInboundPerMinute = 60
)

type apiError struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

type apiResponse struct {
	OK                 bool   `json:"ok"`
	MessageID          string `json:"message_id,omitzero"`
	RecipientSessionID string `json:"recipient_session_id,omitzero"`
	Duplicate          bool   `json:"duplicate,omitzero"`
	HopCount           int    `json:"hop_count,omitzero"`
	// Waiting says why an accepted message is not read now (work item
	// 408, ADR 0018): `offline`, `hold` or `refuse`, the recipient's own
	// state and inbound policy as the roster showed them when the gateway
	// read it for this request (protocol.SessionRecord.Waits). The status
	// is 202 either way, since the message is accepted either way; a
	// service that reads the status alone is told what it was told before.
	// Absent: nothing the gateway read says that the message waits. It is
	// absent beside `duplicate` too: that message was accepted by an
	// earlier request and may have been read since.
	Waiting  []string     `json:"waiting,omitzero"`
	Sessions []rosterLine `json:"sessions,omitzero"`
	Error    *apiError    `json:"error,omitzero"`
}

// rosterLine is what GET /v1/sessions shows for one session: enough to
// address it, nothing more. Names, labels and harness names are
// unverified session-reported text, so handleRoster sanitises them.
type rosterLine struct {
	SessionID   string `json:"session_id"`
	SessionName string `json:"session_name"`
	HumanLabel  string `json:"human_label,omitzero"`
	State       string `json:"state"`
	Activity    string `json:"activity"`
	Harness     string `json:"harness,omitzero"`
}

// Handler is the inbound HTTP API. perMinute <= 0 means the default.
func (g *Gateway) Handler(perMinute int) http.Handler {
	if perMinute <= 0 {
		perMinute = DefaultInboundPerMinute
	}
	lim := &limiter{per: time.Minute / time.Duration(perMinute), burst: perMinute, now: g.cfg.Now}
	mux := http.NewServeMux()
	mux.HandleFunc("GET "+PathHealth, func(w http.ResponseWriter, _ *http.Request) {
		if g.SessionID() == "" {
			writeJSON(w, http.StatusServiceUnavailable, &apiResponse{Error: &apiError{Code: "unavailable", Message: "not registered yet"}})
			return
		}
		writeJSON(w, http.StatusOK, &apiResponse{OK: true})
	})
	mux.HandleFunc("POST "+PathMessages, func(w http.ResponseWriter, r *http.Request) {
		body, ok := g.readSigned(w, r, true)
		if !ok {
			return
		}
		if !lim.allow() {
			w.Header().Set("Retry-After", "5")
			writeJSON(w, http.StatusTooManyRequests, &apiResponse{Error: &apiError{Code: "rate_limited", Message: "too many requests"}})
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), inboundTimeout)
		defer cancel()
		status, resp := g.handleSend(ctx, body, r.Header.Get(HeaderSignature))
		writeJSON(w, status, resp)
	})
	mux.HandleFunc("GET "+PathSessions, func(w http.ResponseWriter, r *http.Request) {
		if _, ok := g.readSigned(w, r, false); !ok {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), inboundTimeout)
		defer cancel()
		status, resp := g.handleRoster(ctx)
		writeJSON(w, status, resp)
	})
	return mux
}

// readSigned reads at most MaxInboundBytes and verifies the signature
// before anything else looks at the body. It writes the refusal itself.
func (g *Gateway) readSigned(w http.ResponseWriter, r *http.Request, wantJSON bool) ([]byte, bool) {
	if wantJSON {
		mt, _, err := mime.ParseMediaType(r.Header.Get("Content-Type"))
		if err != nil || mt != "application/json" {
			writeJSON(w, http.StatusUnsupportedMediaType, &apiResponse{Error: &apiError{Code: "invalid_input", Message: "Content-Type must be application/json"}})
			return nil, false
		}
	}
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, MaxInboundBytes))
	if err != nil {
		var tooBig *http.MaxBytesError
		if errors.As(err, &tooBig) {
			writeJSON(w, http.StatusRequestEntityTooLarge, &apiResponse{Error: &apiError{Code: "invalid_input", Message: "request body too large"}})
		} else {
			writeJSON(w, http.StatusBadRequest, &apiResponse{Error: &apiError{Code: "invalid_input", Message: "request body unreadable"}})
		}
		return nil, false
	}
	if err := Verify(g.cfg.Secret, r.Header.Get(HeaderTimestamp), r.Header.Get(HeaderSignature), body, g.cfg.Now(), g.cfg.MaxSkew); err != nil {
		g.log.Warn("inbound request refused", slog.String("reason", err.Error()))
		writeJSON(w, http.StatusUnauthorized, &apiResponse{Error: &apiError{Code: "unauthenticated", Message: err.Error()}})
		return nil, false
	}
	if g.SessionID() == "" {
		writeJSON(w, http.StatusServiceUnavailable, &apiResponse{Error: &apiError{Code: "unavailable", Message: "the gateway is not registered yet"}})
		return nil, false
	}
	return body, true
}

func (g *Gateway) handleSend(ctx context.Context, body []byte, signature string) (int, *apiResponse) {
	var in InboundRequest
	if err := json.Unmarshal(body, &in, json.RejectUnknownMembers(true)); err != nil {
		return fail(http.StatusBadRequest, "invalid_input", "the body is not a valid request document (unknown members are refused)")
	}
	if err := in.Validate(); err != nil {
		return fail(http.StatusBadRequest, "invalid_input", err.Error())
	}
	recipient, replyTo, waits, status, resp := g.route(ctx, &in)
	if resp != nil {
		return status, resp
	}
	text := frameInbound(&in)
	if len(text) > protocol.MaxBodyBytes {
		return fail(http.StatusRequestEntityTooLarge, "invalid_input", "text is too long for one Brigade message")
	}
	key := "webhook:sig:" + signatureKey(signature)
	if in.ID != "" {
		key = "webhook:id:" + in.ID
	}
	self := g.SessionID()
	req := &protocol.SendRequest{
		SenderSessionID:    self,
		RecipientSessionID: recipient,
		Body:               text,
		Summary:            protocol.SanitizeSummary(in.Summary),
		ReplyTo:            replyTo,
		IdempotencyKey:     key,
	}
	res, err := g.be.Send(ctx, req)
	var pe *protocol.Error
	if req.ReplyTo != "" && errors.As(err, &pe) && pe.Code == protocol.CodeNotFound {
		// The answered message aged out of the backend: send unthreaded.
		req.ReplyTo, req.IdempotencyKey = "", key+":unthreaded"
		res, err = g.be.Send(ctx, req)
	}
	if err != nil {
		return backendFailure(err)
	}
	if rerr := g.st.remember(res.MessageID, threadEntry{
		Direction: dirIn, Peer: res.RecipientSessionID, Ref: in.Ref, At: g.cfg.Now().UTC(),
	}); rerr != nil {
		g.log.Warn("gateway state not saved", slog.String("error", rerr.Error()))
	}
	if res.Duplicate {
		// The backend had this message already: it was accepted by an
		// earlier request, and its recipient may have read it before
		// going offline. The roster of now says nothing about it.
		waits = nil
	}
	return http.StatusAccepted, &apiResponse{
		OK: true, MessageID: res.MessageID, RecipientSessionID: res.RecipientSessionID,
		Duplicate: res.Duplicate, HopCount: res.HopCount, Waiting: waits,
	}
}

// route decides the recipient and the reply_to to send with, and says why
// the message will wait for that recipient, when the roster shows it.
func (g *Gateway) route(ctx context.Context, in *InboundRequest) (recipient, replyTo string, waits []string, status int, resp *apiResponse) {
	replyTo = in.ReplyTo
	if in.To == "" && in.Member == "" {
		e, ok := g.st.thread(in.ReplyTo)
		if !ok {
			status, resp = fail(http.StatusNotFound, "not_found", "reply_to is not a message this gateway carried; give to or member")
			return "", "", nil, status, resp
		}
		// The thread names the recipient, so the roster is read for one
		// thing only: whether that session reads the reply now. A reply
		// never needed the roster to be sent, and a roster that cannot be
		// read, or is slow, neither stops one nor spends its time: the
		// read has a short wait of its own, and the answer then says
		// nothing of waiting.
		rctx, cancel := context.WithTimeout(ctx, g.replyRoster)
		list, err := g.be.ListSessions(rctx, true)
		cancel()
		if err != nil {
			g.log.Warn("the roster was not read for a reply; its answer says nothing of waiting", slog.String("error", err.Error()))
			return e.Peer, replyTo, nil, 0, nil
		}
		return e.Peer, replyTo, waitsOf(e.Peer, list.Sessions), 0, nil
	}
	list, err := g.be.ListSessions(ctx, true)
	if err != nil {
		status, resp = backendFailure(err)
		return "", "", nil, status, resp
	}
	var rerr error
	if in.To != "" {
		recipient, rerr = resolveSession(in.To, list.Sessions)
	} else {
		recipient, rerr = resolveMember(in.Member, list.Sessions)
	}
	var re *resolveError
	if errors.As(rerr, &re) {
		code, st := "invalid_input", http.StatusBadRequest
		if re.notFound {
			code, st = "not_found", http.StatusNotFound
		}
		status, resp = fail(st, code, re.msg)
		return "", "", nil, status, resp
	}
	if recipient == g.SessionID() {
		status, resp = fail(http.StatusBadRequest, "invalid_input", "the gateway does not message itself")
		return "", "", nil, status, resp
	}
	return recipient, replyTo, waitsOf(recipient, list.Sessions), 0, nil
}

// waitsOf is why a message to the session id waits, by the roster's row
// for it: nil when the row says nothing of waiting, and when there is no
// row (the send that follows is what answers for a session that is gone).
func waitsOf(id string, sessions []protocol.SessionRecord) []string {
	for i := range sessions {
		if sessions[i].SessionID == id {
			return sessions[i].Waits()
		}
	}
	return nil
}

func (g *Gateway) handleRoster(ctx context.Context) (int, *apiResponse) {
	list, err := g.be.ListSessions(ctx, false)
	if err != nil {
		return backendFailure(err)
	}
	out := &apiResponse{OK: true, Sessions: []rosterLine{}}
	for i := range list.Sessions {
		s := &list.Sessions[i]
		if IsGatewayHarness(s.Harness) || s.Inbound == protocol.InboundRefuse {
			continue
		}
		// harness is session-reported free text that Validate only requires to
		// be non-empty UTF-8, so it is sanitised like every other display of it
		// (commands.format's roster row does the same): the filter above is the
		// one place that must keep reading the raw value. state and activity
		// need nothing — activity is oneOf-validated at registration and state
		// is the backend's own enum.
		out.Sessions = append(out.Sessions, rosterLine{
			SessionID: s.SessionID, SessionName: protocol.SanitizeName(s.SessionName),
			HumanLabel: protocol.SanitizeLabel(s.HumanLabel), State: s.State, Activity: s.Activity,
			Harness: protocol.SanitizeAttribute(s.Harness),
		})
	}
	return http.StatusOK, out
}

// signatureKey shortens a verified signature header to an idempotency key
// suffix: the first 40 hex digits identify the (timestamp, body) pair.
func signatureKey(sig string) string {
	hex := sig[len(signatureScheme)+1:]
	return hex[:min(40, len(hex))]
}

func backendFailure(err error) (int, *apiResponse) {
	var pe *protocol.Error
	if !errors.As(err, &pe) {
		return fail(http.StatusBadGateway, "unavailable", "the Brigade adapter failed")
	}
	switch pe.Code {
	case protocol.CodeInvalidInput:
		return fail(http.StatusBadRequest, string(pe.Code), pe.Message)
	case protocol.CodeNotFound:
		return fail(http.StatusNotFound, string(pe.Code), pe.Message)
	case protocol.CodeConflict, protocol.CodeLoopDetected:
		return fail(http.StatusConflict, string(pe.Code), pe.Message)
	case protocol.CodeRateLimited:
		return fail(http.StatusTooManyRequests, string(pe.Code), pe.Message)
	case protocol.CodeUnavailable:
		return fail(http.StatusServiceUnavailable, string(pe.Code), pe.Message)
	case protocol.CodeInternal, protocol.CodeUsage, protocol.CodeUnauthenticated, protocol.CodeUnauthorized,
		protocol.CodeProtocolMismatch, protocol.CodeConfig:
		return fail(http.StatusBadGateway, string(pe.Code), "the Brigade backend refused the gateway")
	default:
		return fail(http.StatusBadGateway, "internal", "the Brigade backend refused the gateway")
	}
}

func fail(status int, code, msg string) (int, *apiResponse) {
	return status, &apiResponse{Error: &apiError{Code: code, Message: msg}}
}

func writeJSON(w http.ResponseWriter, status int, v *apiResponse) {
	data, err := json.Marshal(v)
	if err != nil {
		status, data = http.StatusInternalServerError, []byte(`{"ok":false}`)
	}
	w.Header().Set("Content-Type", "application/json")
	w.Header().Set("Cache-Control", "no-store")
	w.Header().Set("X-Content-Type-Options", "nosniff")
	w.WriteHeader(status)
	//nolint:gosec // G705: JSON from json.Marshal, served as application/json with nosniff to a loopback client
	_, _ = w.Write(append(data, '\n'))
}

// limiter is a token bucket shared by every caller.
type limiter struct {
	mu     sync.Mutex
	per    time.Duration
	burst  int
	tokens float64
	last   time.Time
	now    func() time.Time
}

func (l *limiter) allow() bool {
	l.mu.Lock()
	defer l.mu.Unlock()
	now := l.now()
	if l.last.IsZero() {
		l.tokens = float64(l.burst)
	} else {
		l.tokens = min(float64(l.burst), l.tokens+float64(now.Sub(l.last))/float64(l.per))
	}
	l.last = now
	if l.tokens < 1 {
		return false
	}
	l.tokens--
	return true
}
