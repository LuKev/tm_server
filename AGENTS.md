# Agent instructions

- Use Bazel from `server/`; never use `go test` or `go build`.
- Before shipping any client change, run `bazel test //:client_build_test --test_output=errors`. Railway builds from `client/`; strict TypeScript failures block deployment.
- Maintain shared `NOTES.md`: capture durable decisions, constraints, gotchas, and follow-ups.

## Skills

- `reduce-tech-debt` ([SKILL.md](skills/reduce-tech-debt/SKILL.md)): use for removing dead code, consolidating duplication, or safe maintainability refactors.
