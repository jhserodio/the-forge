# Branching strategy

Trunk-based development: a protected `main` and short-lived branches named `<type>/<issue-id>-<description>`, for example `feat/12-model-profiles`.

| Setting on `main` | Policy |
| --- | --- |
| Direct pushes | Prohibited after the initial bootstrap. |
| Force pushes and deletion | Prohibited. |
| Pull requests and status checks | Required. |
| Review conversations | Resolved before merge. |
| Merge method | Squash. |

## Solo-maintainer exception

While the founder is the only maintainer, pull requests and checks are still used but independent approval is not enforced. The exception ends when a second eligible reviewer exists.

These settings are applied once the repository is hosted.
