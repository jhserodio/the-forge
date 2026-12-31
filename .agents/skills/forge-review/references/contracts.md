# Contracts to protect

What must hold in each area, and the tests that hold it. A change to an area runs its tests and adds the case it introduces. A contract without a test is a gap to report.

| Area | Situation | What must be observed | Tests |
| --- | --- | --- | --- |
| Lifecycle, RFC-0003 | A is busy when B is requested without `--force` | The drain times out, the command fails and A stays active. Two heavy models never overlap | `a_running_request_is_not_interrupted_unless_forced`, `a_running_job_is_not_interrupted`, `the_gpu_lock_is_respected_and_held` |
| Readiness, RFC-0003 | The engine answers 200 before loading | Wait for the expected model, loaded. A failed switch brings the previous one back and reports failure | `start_waits_for_the_weights_not_just_for_an_answer`, `a_broken_model_does_not_cost_the_working_one` |
| Ownership, RFC-0003 | The running unit is not the recorded one | It is not claimed or stopped | `a_service_started_by_someone_else_is_not_claimed` |
| Sleep, RFC-0003 | The model leaves the GPU for RAM | The GPU lock stays held, and starting wakes it | `sleep_frees_the_gpu_and_start_wakes` |
| Updates, RFC-0006 | Corrupt download, full disk or rollback | Size and digest are checked before use. The pin, the comments of the TOML and the running model survive | `a_corrupt_download_is_discarded`, `a_download_that_does_not_fit_is_not_started`, `update_and_rollback_move_only_the_pin`, `a_failed_update_keeps_the_current_version` |
| Monitoring, RFC-0007 | The GPU or the engine stops reporting | The rest of the snapshot is still useful, and the JSON keeps its shape | `a_missing_source_does_not_hide_the_others` |
| History, R10 | A request has a unique marker | It is in no stored file | `nothing_said_to_the_model_is_stored` |
| Commands, R8 and RFC-0003 | Arguments with spaces or punctuation | Boundaries are kept, no shell in between, endpoints on loopback | `a_dry_run_shows_the_command_and_changes_nothing`, `the_end_is_recorded_in_a_directory_with_unusual_characters` |
| Dashboard, RFC-0015 | The person leaves while a model runs | Closing keeps the model running; stopping is a separate choice | `a_model_is_started_from_the_screen_and_survives_it`, `ctrl_c_closes_the_dashboard_with_or_without_the_model` |
| Create, RFC-0017 | A wrong request, or another model waiting for the GPU | A wrong request changes nothing. A finished file is saved before the model leaves, and existing files are never replaced | `a_wrong_request_costs_nothing`, `the_next_model_waits_for_the_files`, `a_request_becomes_files` |
| Attachments, RFC-0017 | An SVG that names other files | They are not opened | `an_svg_is_drawn_on_white_and_opens_nothing` |
