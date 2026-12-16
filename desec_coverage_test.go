package main

import (
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	corev1 "k8s.io/api/core/v1"
	extapi "k8s.io/apiextensions-apiserver/pkg/apis/apiextensions/v1"
	metav1 "k8s.io/apimachinery/pkg/apis/meta/v1"
	"k8s.io/client-go/kubernetes/fake"
	"k8s.io/client-go/rest"
)

// These tests cover the error paths of the deSEC client and the solver's
// secret and configuration handling. A stub server answers each request with
// the status and body the test asks for, so no network is needed.

// stubDesec starts a server that answers every request with the given handler.
func stubDesec(t *testing.T, handler http.HandlerFunc) *httptest.Server {
	t.Helper()
	srv := httptest.NewServer(handler)
	t.Cleanup(srv.Close)
	return srv
}

// respondWith returns a handler that always answers with status and body.
func respondWith(status int, body string) http.HandlerFunc {
	return func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(status)
		_, _ = w.Write([]byte(body))
	}
}

// solverWithToken returns a solver whose cluster holds a secret with the given
// data and whose API calls go to endpoint.
func solverWithToken(endpoint string, data map[string][]byte) *desecDNSProviderSolver {
	sec := &corev1.Secret{
		ObjectMeta: metav1.ObjectMeta{Name: fakeSecretName, Namespace: "default"},
		Data:       data,
	}
	return &desecDNSProviderSolver{client: fake.NewClientset(sec), apiEndpoint: endpoint}
}

func TestNewDesecClientUsesDefaultEndpoint(t *testing.T) {
	c := newDesecClient("", "token")
	if c.endpoint != defaultDesecEndpoint {
		t.Errorf("endpoint = %q, want the default %q", c.endpoint, defaultDesecEndpoint)
	}
}

func TestNewDesecClientTrimsTrailingSlash(t *testing.T) {
	c := newDesecClient("https://example.test/api/v1/", "token")
	if c.endpoint != "https://example.test/api/v1" {
		t.Errorf("endpoint = %q, want the trailing slash removed", c.endpoint)
	}
}

// The zone apex is addressed by "@" when the subname is empty.
func TestRRsetURLUsesAtForTheApex(t *testing.T) {
	c := newDesecClient("https://example.test/api/v1", "token")
	got := c.rrsetURL("example.com", "", "TXT")
	want := "https://example.test/api/v1/domains/example.com/rrsets/@/TXT/"
	if got != want {
		t.Errorf("rrsetURL = %q, want %q", got, want)
	}
}

func TestGetRRsetRejectsAMalformedBody(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusOK, `not json`))
	c := newDesecClient(srv.URL, "token")

	_, _, err := c.getRRset("example.com", "host", "TXT")
	if err == nil || !strings.Contains(err.Error(), "decoding RRset") {
		t.Errorf("error = %v, want a decoding error", err)
	}
}

func TestGetRRsetReportsTheAPIDetail(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusForbidden, `{"detail":"You do not have permission."}`))
	c := newDesecClient(srv.URL, "token")

	_, _, err := c.getRRset("example.com", "host", "TXT")
	if err == nil || !strings.Contains(err.Error(), "You do not have permission.") {
		t.Errorf("error = %v, want the API detail", err)
	}
}

func TestCreateRRsetAcceptsOK(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusOK, `{}`))
	c := newDesecClient(srv.URL, "token")

	if err := c.createRRset("example.com", desecRRset{Subname: "host", Type: "TXT", TTL: 60, Records: []string{"v"}}); err != nil {
		t.Errorf("createRRset with HTTP 200: %v", err)
	}
}

func TestCreateRRsetReportsAFailure(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusBadRequest, `{"detail":"Invalid record."}`))
	c := newDesecClient(srv.URL, "token")

	err := c.createRRset("example.com", desecRRset{Subname: "host", Type: "TXT", TTL: 60, Records: []string{"v"}})
	if err == nil || !strings.Contains(err.Error(), "Invalid record.") {
		t.Errorf("error = %v, want the API detail", err)
	}
}

func TestSetRecordsReportsAFailure(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusInternalServerError, ``))
	c := newDesecClient(srv.URL, "token")

	if err := c.setRecords("example.com", "host", "TXT", []string{"v"}); err == nil {
		t.Error("setRecords should fail on HTTP 500")
	}
}

func TestDeleteRRsetTreatsMissingAsDone(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusNotFound, ``))
	c := newDesecClient(srv.URL, "token")

	if err := c.deleteRRset("example.com", "host", "TXT"); err != nil {
		t.Errorf("deleteRRset on HTTP 404: %v", err)
	}
}

func TestDeleteRRsetReportsAFailure(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusInternalServerError, ``))
	c := newDesecClient(srv.URL, "token")

	if err := c.deleteRRset("example.com", "host", "TXT"); err == nil {
		t.Error("deleteRRset should fail on HTTP 500")
	}
}

// A connection that cannot be made is reported with the method and URL.
func TestDoReportsAConnectionFailure(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(http.ResponseWriter, *http.Request) {}))
	endpoint := srv.URL
	srv.Close()
	c := newDesecClient(endpoint, "token")

	_, _, err := c.do(http.MethodGet, endpoint+"/domains/example.com/rrsets/host/TXT/", nil)
	if err == nil || !strings.Contains(err.Error(), "GET") {
		t.Errorf("error = %v, want a connection error naming the request", err)
	}
}

// apiError falls back to the status code when the body carries no detail.
func TestAPIErrorWithoutDetailNamesTheStatus(t *testing.T) {
	err := apiError(http.MethodGet, http.StatusBadGateway, []byte(`<html>bad gateway</html>`))
	if err == nil || !strings.Contains(err.Error(), "HTTP 502") {
		t.Errorf("error = %v, want the status code", err)
	}
}

func TestDesecSubnameRejectsTheApex(t *testing.T) {
	if _, err := desecSubname("example.com.", "example.com."); err == nil {
		t.Error("the zone apex is not a challenge name")
	}
}

func TestDesecSubnameRejectsANameOutsideTheZone(t *testing.T) {
	if _, err := desecSubname("_acme-challenge.other.org.", "example.com."); err == nil {
		t.Error("a name outside the zone must be rejected")
	}
}

func TestDesecSubnameAcceptsNamesWithOrWithoutDots(t *testing.T) {
	got, err := desecSubname("_acme-challenge.www.example.com", "example.com")
	if err != nil {
		t.Fatalf("desecSubname: %v", err)
	}
	if got != "_acme-challenge.www" {
		t.Errorf("subname = %q, want %q", got, "_acme-challenge.www")
	}
}

func TestNameIsDesec(t *testing.T) {
	if got := (&desecDNSProviderSolver{}).Name(); got != "desec" {
		t.Errorf("Name() = %q, want %q", got, "desec")
	}
}

func TestInitializeCreatesAKubernetesClient(t *testing.T) {
	s := &desecDNSProviderSolver{}
	if err := s.Initialize(&rest.Config{Host: "https://127.0.0.1:6443"}, nil); err != nil {
		t.Fatalf("Initialize: %v", err)
	}
	if s.client == nil {
		t.Fatal("Initialize did not set the Kubernetes client")
	}
}

func TestInitializeRejectsAnInvalidHost(t *testing.T) {
	s := &desecDNSProviderSolver{}
	if err := s.Initialize(&rest.Config{Host: "http://[::1"}, nil); err == nil {
		t.Error("Initialize should reject a malformed host")
	}
}

func TestGetConfigRejectsMissingSolverConfig(t *testing.T) {
	s := solverWithToken("", map[string][]byte{"api-token": []byte(fakeToken)})
	ch := challengeFor(challengeName, fakeZone, "key")
	ch.Config = nil

	if _, err := s.getConfig(ch); err == nil {
		t.Error("getConfig should fail without a secretRef")
	}
}

func TestGetConfigRejectsMalformedSolverConfig(t *testing.T) {
	s := solverWithToken("", map[string][]byte{"api-token": []byte(fakeToken)})
	ch := challengeFor(challengeName, fakeZone, "key")
	ch.Config = &extapi.JSON{Raw: []byte(`{"secretRef":`)}

	_, err := s.getConfig(ch)
	if err == nil || !strings.Contains(err.Error(), "error decoding solver config") {
		t.Errorf("error = %v, want a decoding error", err)
	}
}

func TestGetConfigRejectsAnEmptyToken(t *testing.T) {
	s := solverWithToken("", map[string][]byte{"api-token": []byte("")})
	ch := challengeFor(challengeName, fakeZone, "key")

	_, err := s.getConfig(ch)
	if err == nil || !strings.Contains(err.Error(), "has no 'api-token' key") {
		t.Errorf("error = %v, want the missing key named", err)
	}
}

func TestGetConfigReadsTheSecretInTheConfiguredNamespace(t *testing.T) {
	sec := &corev1.Secret{
		ObjectMeta: metav1.ObjectMeta{Name: fakeSecretName, Namespace: "cert-manager"},
		Data:       map[string][]byte{"api-token": []byte(fakeToken)},
	}
	s := &desecDNSProviderSolver{client: fake.NewClientset(sec)}
	ch := challengeFor(challengeName, fakeZone, "key")
	ch.Config = &extapi.JSON{Raw: []byte(`{"secretRef":"` + fakeSecretName + `","secretNamespace":"cert-manager"}`)}

	cfg, err := s.getConfig(ch)
	if err != nil {
		t.Fatalf("getConfig: %v", err)
	}
	if cfg.apiToken != fakeToken {
		t.Error("getConfig did not read the token from the configured namespace")
	}
}

func TestPresentFailsWhenTheRRsetCannotBeRead(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusInternalServerError, ``))
	s := solverWithToken(srv.URL, map[string][]byte{"api-token": []byte(fakeToken)})

	if err := s.Present(challengeFor(challengeName, fakeZone, "key")); err == nil {
		t.Error("Present should fail when the RRset cannot be read")
	}
}

func TestPresentFailsWhenTheRRsetCannotBeCreated(t *testing.T) {
	// The RRset does not exist (404), and creating it is refused.
	srv := stubDesec(t, func(w http.ResponseWriter, r *http.Request) {
		if r.Method == http.MethodGet {
			respondWith(http.StatusNotFound, ``)(w, r)
			return
		}
		respondWith(http.StatusBadRequest, `{"detail":"Refused."}`)(w, r)
	})
	s := solverWithToken(srv.URL, map[string][]byte{"api-token": []byte(fakeToken)})

	if err := s.Present(challengeFor(challengeName, fakeZone, "key")); err == nil {
		t.Error("Present should fail when the RRset cannot be created")
	}
}

func TestPresentFailsWhenTheValueCannotBeAdded(t *testing.T) {
	// The RRset exists with another value, and updating it is refused.
	srv := stubDesec(t, func(w http.ResponseWriter, r *http.Request) {
		if r.Method == http.MethodGet {
			respondWith(http.StatusOK, `{"subname":"_acme-challenge","type":"TXT","ttl":60,"records":["\"other\""]}`)(w, r)
			return
		}
		respondWith(http.StatusInternalServerError, ``)(w, r)
	})
	s := solverWithToken(srv.URL, map[string][]byte{"api-token": []byte(fakeToken)})

	if err := s.Present(challengeFor(challengeName, fakeZone, "key")); err == nil {
		t.Error("Present should fail when the value cannot be added")
	}
}

func TestCleanUpFailsWithoutTheSecret(t *testing.T) {
	s := solverWithToken("", map[string][]byte{})

	if err := s.CleanUp(challengeFor(challengeName, fakeZone, "key")); err == nil {
		t.Error("CleanUp should fail when the secret is missing")
	}
}

func TestCleanUpRejectsANameOutsideTheZone(t *testing.T) {
	s := solverWithToken("", map[string][]byte{"api-token": []byte(fakeToken)})

	if err := s.CleanUp(challengeFor("_acme-challenge.other.org", fakeZone, "key")); err == nil {
		t.Error("CleanUp should reject a name outside the zone")
	}
}

func TestCleanUpFailsWhenTheRRsetCannotBeRead(t *testing.T) {
	srv := stubDesec(t, respondWith(http.StatusInternalServerError, ``))
	s := solverWithToken(srv.URL, map[string][]byte{"api-token": []byte(fakeToken)})

	if err := s.CleanUp(challengeFor(challengeName, fakeZone, "key")); err == nil {
		t.Error("CleanUp should fail when the RRset cannot be read")
	}
}

func TestCleanUpFailsWhenTheRRsetCannotBeDeleted(t *testing.T) {
	// The RRset holds only this challenge's value, so CleanUp deletes it, and the delete is refused.
	srv := stubDesec(t, func(w http.ResponseWriter, r *http.Request) {
		if r.Method == http.MethodGet {
			respondWith(http.StatusOK, `{"subname":"_acme-challenge","type":"TXT","ttl":60,"records":["\"key\""]}`)(w, r)
			return
		}
		respondWith(http.StatusInternalServerError, ``)(w, r)
	})
	s := solverWithToken(srv.URL, map[string][]byte{"api-token": []byte(fakeToken)})

	if err := s.CleanUp(challengeFor(challengeName, fakeZone, "key")); err == nil {
		t.Error("CleanUp should fail when the RRset cannot be deleted")
	}
}

func TestCleanUpFailsWhenTheValueCannotBeRemoved(t *testing.T) {
	// The RRset holds this value and another one, so CleanUp updates it, and the update is refused.
	srv := stubDesec(t, func(w http.ResponseWriter, r *http.Request) {
		if r.Method == http.MethodGet {
			respondWith(http.StatusOK, `{"subname":"_acme-challenge","type":"TXT","ttl":60,"records":["\"key\"","\"other\""]}`)(w, r)
			return
		}
		respondWith(http.StatusInternalServerError, ``)(w, r)
	})
	s := solverWithToken(srv.URL, map[string][]byte{"api-token": []byte(fakeToken)})

	if err := s.CleanUp(challengeFor(challengeName, fakeZone, "key")); err == nil {
		t.Error("CleanUp should fail when the value cannot be removed")
	}
}
