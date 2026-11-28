# Cleanup review

- Tests cover every changed caller; no unrequested contract changes.
- Shared helpers replace equivalent rules with explicit inputs and simpler callers.
- Removed files/exports have no dynamic, framework, or build callers.
- Diffs are scoped, reversible, and state why each deletion is safe.
