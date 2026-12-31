# Requirements

Initial requirements. Design details belong in RFCs.

| ID | Requirement |
| --- | --- |
| R1 | Operate as a command-line tool. |
| R2 | Read configuration from TOML files. |
| R3 | Start and stop models on a local backend; report readiness and failures. |
| R4 | Prevent two heavy workloads from taking the same GPU through The Forge. |
| R5 | Record each session: model, configuration, start, end and outcome. |
| R6 | Show the active model and hardware use in the terminal. |
| R7 | Support more than one inference backend without changing the commands. |
| R8 | Expose endpoints on the loopback interface by default. |
| R9 | Verify the integrity of downloaded model files. |
| R10 | Never record prompts, responses or secrets in history by default. |
| R11 | Let the active model read chosen code and propose changes that only a person can apply. |
