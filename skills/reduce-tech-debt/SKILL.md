---
name: reduce-tech-debt
description: Reduce maintainability debt by consolidating repeated logic and removing proven dead code without changing behavior.
---

# Reduce Tech Debt

1. Map the stack and use the compiler, linter, type checker or ecosystem
   analyzers to find candidates. Record the baseline and affected callers.
2. Consolidate copies only if at least two callers share the same invariant.
   Prefer a named pure helper with explicit inputs. Skip generated code,
   fixtures that need independence, and materially different rules.
3. Remove dead locals/private helpers before public exports or files. Check
   dynamic use, framework conventions, build targets and external callers.
   Preserve public contracts unless the user authorizes changing them.
4. Keep patches reversible and run the tests/lint for each affected behavior.
   Use the [checklist](references/review-checklist.md) before handing off.

Fallback probes (heuristics, not proof):

```sh
python3 scripts/find_duplicate_blocks.py --root .
python3 scripts/find_unused_ts_exports.py --root .
```
