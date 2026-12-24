---
version: 1
---

# Security

Use this playbook when a task touches authentication, authorization, secrets, untrusted input, network exposure, crypto, personal data, or a new dependency, hardens or exposes a host, or is a security fix. An unchosen default that breaks a rule here is a `must-fix`; a deliberate project choice that differs is a `user decision` with its options and costs, recorded in the project knowledge file.

## Sketch before code

In the plan, name each:
- trust boundary: every entry point (request, file, queue, model output, CLI argument), who controls the data crossing it, and the owner that validates it;
- protected asset: each row, file, endpoint, or secret, its owner, and the permission check enforced there;
- sink: each place untrusted input reaches SQL, a shell, HTML, a file path, an outbound URL, a template, a deserializer, CSV, or JSON;
- secret: where it comes from, who reads it, and what happens on rotation;
- negative path: the request from another user, the malformed input, the expired token, the reused reset token, and what each returns.

## Red flags

- **Missing ownership check**: an object fetched by id with no check that the caller owns it at the owner; a resource id another account can guess or enumerate, where a collection scoped to the caller would do. Check: a negative-path test where user B asks for user A's object.
- **Credential and session flow**: a session that survives logout; a password reset that leaves other sessions alive; a reset token that is guessable, never expires, or works twice; an OAuth2 flow without `state`; an open redirect after login; a login or OTP route with no attempt limit; an OTP echoed in the response; a token in a GET parameter; a cookie without `httpOnly` and `secure`; an email or phone change with no verification sent to the current owner. Check: one negative-path test per case.
- **Untrusted input at a sink**: apply the `{{RIG_HOME}}/contract.md` Security rules at the boundary; build JSON with the serializer; prove the malformed, oversized, and wrong-type cases reject.
- **Uploads**: sanitize the filename, strip metadata, and store the file off the execution path.
- **Browser headers and cookies**: serve every route over HTTPS with HSTS, CSP, `X-Frame-Options`, a CSRF token, and `SameSite` cookies; add subresource integrity to third-party scripts. `X-XSS-Protection` stays absent or `0`.
- **Secret exposure**: check that the value never appears in the tree, the logs, or an error message.
- **Permissive default**: TLS verification off, TLS below 1.2, open CORS, debug mode, a public bind, a datastore with a default password, or a failure path that grants access. Check: a config test or the launch command.
- **Exposed host**: key-only SSH in an allow group, a default-deny firewall, automatic security updates, a non-root service user, a privileged-action log, and a backup. Follow the host guide or CIS Benchmarks for the commands.
- **New dependency**: a named reason, a pinned version, a CVE check, and a read of its install scripts.
- **Untrusted model output**: validate it before any query, shell, path, HTML, or tool call; least-privilege tool permissions; no secrets in prompts; a spend cap.
- **Personal data**: collect the minimum, redact it in logs, name its retention and deletion path, and encrypt it at rest.
- **Security work beyond a change**: name the source and level in the plan and record what stayed out of scope: OWASP ASVS 5.0 for app verification, OWASP Cheat Sheets for one topic, CIS Benchmarks for a host, MITRE ATT&CK or ATLAS for detection and AI threats, and the `mukul975/Anthropic-Cybersecurity-Skills` library for incident response or pentesting.
