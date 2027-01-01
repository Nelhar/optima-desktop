"""Offline Windows x64 build. Never starts the desktop or installs anything."""
from pathlib import Path
import argparse
import hashlib
import os
import re
import secrets
import stat
import subprocess
import sys
import tomllib


# An empty test binary or a module accidentally excluded by cfg can still
# return zero. Pin the regression floor independently of test discovery.
REQUIRED = '''
win::checks::documents_desk_and_live_edit
win::checks::old_window_command_cannot_target_successor
win::checks::late_completion_never_crosses_book_instances
win::layout::tests::default_minimum_matches_control_03
win::layout::tests::docking_matrix_keeps_targets_in_their_panels
win::layout::tests::empty_inverted_and_extreme_inputs_stay_bounded
win::layout::tests::horizontal_frame_splits_odd_padding_at_125_percent
win::layout::tests::workspace_centres_never_overlap
shortcuts_are_session_only_and_undo_is_atomic
win::parity::child_refusal_preserves_draft_and_undo
win::parity::compensate_partial_placement_and_retry_close
win::parity::book_input_boundary
win::parity::consent_space_requires_matching_release
win::parity::deliberate_consent_and_revocation_on_press
win::parity::drag_and_reopen_no_capture_or_resource_growth
win::parity::failed_dpi_recovers_on_real_resize
win::parity::queued_space_cancel_and_shortcut_identity
win::parity::real_hwnd_matrix_192_and_glyphs
win::profile_test::op03_file_compatibility
win::raster::frames_include_focus_and_foreground_ink
win::raster::glass_workspace_and_tile_readback
win::raster::glass_retry_after_failed_background
win::raster::fallback_requires_complete_child
win::raster::composition::rejected_hresult_requires_verified_cleanup
win::glass::nested_draw_preserves_renderer
win::glass::repeated_button_reuses_only_identical_pixels
win::glass::short_button_copy_repaints_whole_frame
win::raster::button_cache_matches_direct_and_respects_clip
win::raster::cached_partial_write_and_gdi_retry
win::raster::cached_button_complex_clip_and_moved_origin
win::raster::glass_background_matches_full_target
win::raster::glass_background_old_plan_and_failed_fill
win::raster::gdi_frame_clip_requires_success
win::raster::gdi_static_failure_requires_clean_frame
win::raster::glass_second_panel_failure_retries
win::steps::tests::selected_tile_name
win::steps::tests::return_to_launch_control
win::raster::high_contrast_uses_system_ink_and_preserves_dc
win::steps::tests::coordinates_reach_receipt_and_return
win::steps::tests::glass_states_and_system_contrast
win::steps::tests::glass_refresh_includes_settings
win::steps::tests::glass_selection_survives_cancel
win::steps::tests::glass_task_fallback
win::steps::tests::glass_task_menu_round_trip
win::steps::tests::glass_refusal_preserves_context
win::parity::glass_matrix_and_resources
win::steps::tests::tile_selection_is_independent_of_focus
win::steps::tests::step_session_rejects_replay_and_foreign_input
win::workspace_tests::workspace_editor_flags_are_session_only
win::workspace_tests::workspace_editor_island_menu_is_draft
win::workspace_tests::workspace_tiles_select_move_and_open
win::workspace_tests::hide_refusal_preserves_selected_tile
win::workspace_tests::late_focus_refusal_rolls_back_switch
win::workspace_tests::failed_compensation_retries_original_frame
win::workspace_tests::refused_launch_keeps_closed_document_absent
win::workspace_tests::late_launch_failure_discards_only_new_instance
win::workspace_tests::arrows_respect_actual_tile_positions
win::workspace_tests::workspace_tile_menu_hides_and_keeps_islands
win::workspace_tests::workspace_panel_tracks_live_windows
win::workspace_tests::notices_lazy_empty_and_settings
win::workspace_tests::notice_tests::nested_review_during_quiet_keeps_source
win::workspace_tests::notice_tests::nested_review_during_right_selection
win::workspace_tests::notice_tests::nested_review_during_left_selection
win::workspace_tests::notice_tests::direct_delete_after_nested_left_selection
win::workspace_tests::notice_tests::direct_delete_after_nested_right_selection
win::workspace_tests::notice_tests::nested_close_updates_quiet_list
win::workspace_tests::notice_tests::nested_cancel_during_selection_disarms_release
win::workspace_tests::notice_tests::late_settings_failure_restores_only_notices
win::workspace_tests::notice_tests::eviction_never_retargets_held_delete
win::workspace_tests::notice_tests::broken_layout_blocks_notice_deletion
win::workspace_tests::notices_remote_dirty_focus_rollback_and_retry
win::workspace_tests::notice_tests::review_notice_returns_to_live_book_on_other_desk
win::workspace_tests::notice_tests::review_notice_two_clicks_to_other_desk
win::workspace_tests::notice_tests::astra_book_edit_during_declined_close_cancels_pending
win::workspace_tests::notice_tests::astra_book_edit_during_declined_close_cancels_question
win::workspace_tests::mixed_tests::mixed_held_enter_cannot_follow_notice_after_desk_switch
win::workspace_tests::notice_tests::declined_close_blocks_nested_button
win::workspace_tests::notice_tests::declined_close_defers_nested_tick
win::workspace_tests::notice_tests::astra_book_declined_close_without_edit_keeps_pending
win::workspace_tests::notice_tests::declined_close_filters_book_commands
win::workspace_tests::notice_tests::revoked_review_does_not_post_notice
win::workspace_tests::notice_tests::review_notice_rejects_replacement_book_and_stays_unread
win::workspace_tests::notices_history_quiet_and_removal
win::workspace_tests::notices_cancel_and_refresh_invalidate_click
win::workspace_tests::notices_reject_failed_and_unchanged_settings
win::workspace_tests::notice_tests::astra_search_cancel_in_selection_parent
win::workspace_tests::notice_tests::astra_search_cancel_in_selection_list
win::workspace_tests::notice_tests::astra_search_change_under_mouse_does_not_redirect
win::workspace_tests::notice_tests::astra_search_change_during_rebuild_keeps_latest_query
win::workspace_tests::notice_tests::search_changed_while_hiding_recovers_latest_results
win::workspace_tests::notice_tests::astra_search_late_failure_hides_shortcut_flags
win::workspace_tests::notice_tests::astra_search_return_from_book_empty_results
win::workspace_tests::notice_tests::return_from_book_preserves_open_center
win::workspace_tests::notice_tests::search_reentry_during_keyboard_selection
win::workspace_tests::notice_tests::search_reentry_during_enter_requires_new_action
win::workspace_tests::notice_tests::search_repeated_changes_defer_and_invalidate
win::workspace_tests::notice_tests::search_during_close_rebuild
win::workspace_tests::notice_tests::search_during_close_selection
win::workspace_tests::notice_tests::search_split_click_on_background_is_inert
win::workspace_tests::notice_tests::search_setting_retries_one_refusal
win::workspace_tests::notice_tests::astra_notice_split_release_requires_fresh_press
win::workspace_tests::notice_tests::astra_notice_enter_cannot_follow_removed_row
win::workspace_tests::notice_tests::notice_outside_release_routes_are_independent
win::workspace_tests::notice_tests::notice_buttons_keep_direct_clicks
win::workspace_tests::explorer_search_button_menu
win::workspace_tests::explorer_downloads_by_name
win::workspace_tests::explorer_exact_destinations
win::workspace_tests::explorer_failure_keeps_context
win::workspace_tests::explorer_stale_selection
win::workspace_tests::explorer_menu_cancellation
win::workspace_tests::explorer_focus_loss_cancels_press
win::workspace_tests::explorer_cancel_during_preparation
win::workspace_tests::explorer_mouse_from_unfiltered_list
win::workspace_tests::explorer_escape_before_submit
win::workspace_tests::explorer_direct_escape_before_submit
win::workspace_tests::explorer_route_escape_before_submit
win::workspace_tests::explorer_nested_enter_repeat
win::workspace_tests::return_tests::o1_escape_hint_follows_only_a_live_remote_book
win::workspace_tests::return_tests::o1_return_after_preparing_escape
win::workspace_tests::return_tests::o1_return_after_search_menu_cancel
win::workspace_tests::return_tests::o1_return_after_downloads_denied_then_accepted
win::workspace_tests::return_tests::o1_return_after_unconfirmed_downloads_without_retry
win::workspace_tests::return_tests::o1_return_after_confirmed_desk_two_deletion
win::workspace_tests::return_tests::o1_return_after_query_roundtrip
win::workspace_tests::explorer_early_query_blur
win::workspace_tests::explorer_query_focus_roundtrip
win::workspace_tests::explorer_cancel_is_not_failure
win::workspace_tests::explorer_menu_escape_before_submit
win::workspace_tests::explorer_lookup_failure_never_submits
win::workspace_tests::search_closed_receipt_by_name
win::workspace_tests::search_keyboard_settings_and_cancel
win::workspace_tests::search_mouse_and_stale_result
win::workspace_tests::search_cancel_at_list_or_desk_requires_fresh_click
win::workspace_tests::search_rejects_replaced_book
win::workspace_tests::search_receipt_focus_failure_and_retry
win::workspace_tests::search_refused_setting_keeps_query
win::workspace_tests::search_remote_dirty_focus_rollback_and_retry
win::workspace_tests::spaces_create_switch_and_follow_book
win::workspace_tests::spaces_move_delete_preserves_edit_and_pair
win::workspace_tests::spaces_remote_dirty_focus_rollback_and_retry
win::workspace_tests::spaces_reuse_slot_and_reject_old_release
win::workspace_tests::task_menu_restore_preserves_edit
win::workspace_tests::task_menu_close_protects_pair_and_focus
win::workspace_tests::task_menu_rejects_reentry_and_replacement
win::workspace_tests::task_menu_right_release_requires_matching_press
win::workspace_tests::workspace_panel_rejects_stale_space
win::workspace_tests::posted_panel_click_cannot_select_successor
win::workspace_tests::nested_resize_uses_final_client
win::workspace_tests::status_resize_uses_final_client
win::workspace_tests::paired_close_supersedes_failed_switch
win::workspace_tests::posted_enter_cannot_select_successor
win::workspace_tests::stale_permission_cannot_read_new_request
win::workspace_tests::closed_receipt_opens_from_tile_with_gesture_cue
failed_second_placement_is_compensated_even_after_partial_effect
op03_exact_records_and_corruption
preview_and_undo_survive_write_failures_and_noops
blank_criteria_follow_unicode_whitespace
review_requires_a_deliberate_choice_and_exact_job
'''.split()


def verify_tests(text):
    passed = re.findall(r'^test (\S+) \.\.\. ok$', text, re.M)
    missing = [name for name in REQUIRED if passed.count(name) != 1]
    if missing:
        raise SystemExit('Missing or duplicated mandatory test: ' + ', '.join(missing))
    # Check every suite, even one contributing no successful test names.
    summary = re.compile(r'test result: ok\. ([0-9]+) passed; 0 failed; 0 ignored; '
                         r'0 measured; 0 filtered out;(?: finished in [0-9.]+s)?')
    pending = 0
    for line in text.splitlines():
        if line.startswith('test result:'):
            match = summary.fullmatch(line)
            if not match or int(match[1]) != pending:
                raise SystemExit('Unexpected test suite: ' + line)
            pending = 0
        elif re.fullmatch(r'test \S+ \.\.\. ok', line):
            pending += 1
    if pending or len(passed) != len(set(passed)):
        raise SystemExit('Unexpected test totals, duplicates or skipped tests')
    print(f'Verified {len(passed)} individual tests; mandatory: {len(REQUIRED)}')


def checked(p):
    p = Path(p).absolute()
    if p.drive.upper() not in ('E:', 'F:') or p.resolve() != p or not p.exists():
        raise SystemExit(f'Unsafe or missing path: {p}')
    return p


def seed(registry, home, lock):
    index = 'index.crates.io-1949cf8c6b5b557f'
    def copy(rel, checksum=None):
        data = checked(registry / rel).read_bytes()
        if checksum and hashlib.sha256(data).hexdigest() != checksum:
            raise SystemExit(f'Package hash mismatch: {rel}')
        dest = home / 'registry' / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        checked(dest.parent)
        with dest.open('xb') as f:
            f.write(data)
    idx = Path('index') / index
    copy(idx / 'config.json')
    for pkg in tomllib.loads(lock.read_text(encoding='utf-8'))['package']:
        if 'source' not in pkg:
            continue
        name, version = pkg['name'], pkg['version']
        if (pkg['source'] != 'registry+https://github.com/rust-lang/crates.io-index' or
                not name.replace('-', '').isalnum() or not version.replace('.', '').isdigit()):
            raise SystemExit('Unexpected dependency')
        rel = Path('3') / name[0] if len(name) == 3 else Path(name[:2]) / name[2:4]
        copy(idx / '.cache' / rel / name)
        copy(Path('cache') / index / f'{name}-{version}.crate', pkg['checksum'])


def check_tree(folder):
    # Inspect before descending, including the reuse case and dangling links.
    # Private build tree, no concurrent writers; not a sandbox against races.
    pending = [folder]
    while pending:
        path = pending.pop()
        info = path.lstat()
        if info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise SystemExit(f'Redirected build path: {path}')
        if stat.S_ISDIR(info.st_mode):
            pending.extend(path.iterdir())
        elif not stat.S_ISREG(info.st_mode):
            raise SystemExit(f'Unexpected build path: {path}')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--rust-bin', required=True, type=Path)
    ap.add_argument('--llvm-bin', required=True, type=Path)
    ap.add_argument('--registry', required=True, type=Path)
    ap.add_argument('--mode', choices=['check', 'test', 'release', 'lint', 'format', 'fmt'], default='test')
    ap.add_argument('--cache', help='Reuse the private build tree (hex suffix only)')
    args = ap.parse_args()
    root = checked(Path(__file__).absolute().parent)
    target = checked(root.parent / 'target')
    if target.drive.upper() != 'F:' or root.name != 'rust' or not sys.flags.isolated or not sys.dont_write_bytecode:
        raise SystemExit('Use isolated Python -I -B and a checkout on F:')
    for name in ('TEMP', 'TMP', 'TMPDIR', 'USERPROFILE', 'HOME', 'APPDATA', 'LOCALAPPDATA'):
        if checked(os.environ.get(name, '')) != target:
            raise SystemExit(f'{name} must point to the project target')
    for ancestor in [root, *root.parents]:
        if os.path.lexists(ancestor / '.cargo'):
            raise SystemExit('Unexpected inherited Cargo configuration')
    rust, llvm, registry = map(checked, (args.rust_bin, args.llvm_bin, args.registry))
    linker = checked(llvm / 'x86_64-w64-mingw32-gcc.exe')
    lock = checked(root / 'Cargo.lock')
    checked(root / 'Cargo.toml')
    for src in root.rglob('*'):
        checked(src)
    key = args.cache or secrets.token_hex(6)
    if len(key) != 12 or not all(c in '0123456789abcdef' for c in key):
        raise SystemExit('Invalid cache key')
    folder = target / ('rust-' + key)
    if not args.cache:
        folder.mkdir()
        checked(folder)
        seed(registry, folder / 'cargo', lock)
    else:
        check_tree(folder)
    checked(folder / 'cargo')
    for name in ('config','config.toml'):
        if os.path.lexists(folder / 'cargo' / name):
            raise SystemExit('Unexpected Cargo config')
    log = folder / ('log-' + secrets.token_hex(5) + '.txt')
    print('Journal:', log, flush=True)
    env = dict.fromkeys('TMP TEMP TMPDIR HOME USERPROFILE APPDATA LOCALAPPDATA XDG_CACHE_HOME RUSTUP_HOME'.split(),str(folder))
    env.update(PATH=f'{rust};{llvm}', CARGO_HOME=str(folder / 'cargo'), CARGO_NET_OFFLINE='true',
               CARGO_TARGET_DIR=str(folder / 'out'), CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=str(linker),
               # Panic locations inside bindings must not disclose a local user name
               # or vary with the random Cargo home. Keep paths with spaces intact.
               CARGO_ENCODED_RUSTFLAGS='\x1f'.join([
                   '-C', 'link-self-contained=yes', '-C', 'link-arg=-Wl,--no-insert-timestamp',
                   f'--remap-path-prefix={folder}=optima-build',
               ]))
    cmd = {'check':['check','--all-targets'], 'test':['test','--release','--no-fail-fast','--','--test-threads=1'],
           'release':['build','--release','--bins'], 'lint':['clippy','--all-targets','--','-D','warnings'],
           'format':['fmt','--all','--','--check'], 'fmt':['fmt','--all']}[args.mode]
    if args.mode not in ('format', 'fmt'):
        cmd[1:1] = ['--frozen','--offline','--features','hidden-checks']
    with log.open('xb') as f:
        result = subprocess.run([checked(rust / 'cargo.exe'), *cmd],cwd=root,env=env,stdout=f,stderr=subprocess.STDOUT,timeout=240)
    output = log.read_text(encoding='utf-8',errors='replace')
    # Negative controls check the specific diagnostic, often after all test names.
    print(output if args.mode == 'test' else output[:10000])
    if result.returncode:
        raise SystemExit(result.returncode)
    if args.mode == 'test':
        verify_tests(output)
    if args.mode == 'release':
        for exe in sorted((folder / 'out/release').glob('*.exe')):
            data = checked(exe).read_bytes()
            digest = hashlib.sha256(data).hexdigest()
            if exe.name == 'optima-checks.exe':
                # Cargo hardlinks its outputs. Benchmark only an independent,
                # content-addressed, single-link copy, never the GUI binary.
                dest = folder / ('checks-' + digest + '.exe')
                if not os.path.lexists(dest):
                    with dest.open('xb') as f:
                        f.write(data)
                if checked(dest).stat().st_nlink != 1 or dest.read_bytes() != data:
                    raise SystemExit('Check host snapshot mismatch')
            print(exe.name, digest)
        print('Built; no GUI application launched.')


if __name__ == '__main__':
    main()
