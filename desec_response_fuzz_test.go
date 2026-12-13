package main

import (
	"net/http"
	"net/http/httptest"
	"testing"
)

// fuzzDesecServer answers every request with the given body, so a fuzzed
// input is what the deSEC client parses. It never leaves the local machine.
func fuzzDesecServer(t *testing.T, body []byte) *httptest.Server {
	t.Helper()
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusOK)
		_, _ = w.Write(body)
	}))
	t.Cleanup(srv.Close)
	return srv
}

// FuzzDesecRRsetResponse feeds arbitrary bodies to the RRset decoding of the
// deSEC client. The check is that decoding never panics; malformed input must
// come back as an error.
func FuzzDesecRRsetResponse(f *testing.F) {
	f.Add([]byte(`{"subname":"_acme-challenge","name":"_acme-challenge.example.com.","type":"TXT","ttl":3600,"records":["\"token\""]}`))
	f.Add([]byte(`{"subname":"","type":"TXT","ttl":0,"records":[]}`))
	f.Add([]byte(`{"records":"not-a-list"}`))
	f.Add([]byte(`{"detail":"Not found."}`))
	f.Add([]byte(`null`))
	f.Add([]byte(`<html>502 Bad Gateway</html>`))
	f.Add([]byte(``))

	f.Fuzz(func(t *testing.T, body []byte) {
		srv := fuzzDesecServer(t, body)
		client := newDesecClient(srv.URL, "test-token")
		_, _, _ = client.getRRset("example.com", "_acme-challenge", "TXT")
	})
}

// FuzzDesecAPIError feeds arbitrary error bodies to the code that reads the
// API's "detail" message. The check is that it never panics.
func FuzzDesecAPIError(f *testing.F) {
	f.Add([]byte(`{"detail":"Authentication failed."}`))
	f.Add([]byte(`{"detail":""}`))
	f.Add([]byte(`{"detail":null}`))
	f.Add([]byte(`["unexpected","array"]`))
	f.Add([]byte(`<html>503 Service Unavailable</html>`))
	f.Add([]byte(``))

	f.Fuzz(func(t *testing.T, body []byte) {
		_ = apiError(http.MethodGet, http.StatusBadRequest, body)
	})
}
