"""Sensitivity checks on private copies. No edits to the checkout or GUI launch."""
from pathlib import Path
import argparse
import hashlib
import os
import re
import runpy
import secrets
import subprocess
import sys


CASES = {
    'book-nested-button': ('win/docs.rs', 'if host.closing.get() {', 'if false {',
                           'nested event consumed pending review: 513'),
    'book-nested-tick': ('win/docs.rs', 'if !host.closing.get()', 'if true',
                         'nested event consumed pending review: 275'),
    'mixed-held': ('win/mixed_tests.rs', 'key(a, VK_RETURN, WM_KEYDOWN, true);',
                   'key(a, VK_RETURN, WM_KEYUP, false); key(a, VK_RETURN, WM_KEYDOWN, false);',
                   'held Enter opened another row'),
    'return-required': ('win/return_tests.rs', '#[test]\nfn o1_return_after_preparing_escape()',
                       '#[cfg(any())]\nfn o1_return_after_preparing_escape()',
                       'Missing or duplicated mandatory test: win::workspace_tests::return_tests::o1_return_after_preparing_escape'),
    'return-retry': ('win/host.rs', 'self.folders.requests.borrow_mut().push(id);',
                     'self.folders.requests.borrow_mut().extend([id, id]);', 'Fake folder handoffs'),
    'return-target': ('win/explorer.rs', 'Self::Downloads => FOLDERID_Downloads,',
                      'Self::Downloads => FOLDERID_Documents,', 'Fake folder handoffs'),
    'return-text': ('win/return_tests.rs', "queue(a, own_focus(a), WM_CHAR, '!' as usize, 1);",
                    "send(docs.edit, EM_SETSEL, 0, -1); queue(a, own_focus(a), WM_CHAR, '!' as usize, 1);",
                    'lost or replaced Book text'),
    'orphan': ('win/search.rs', 'if k == VK_RETURN.0 && repeated(msg.lParam) {',
               'if k == VK_RETURN.0 && repeated(msg.lParam) && self.search.reading_selection.get() {', 'orphan repeat submitted'),
    'early-route': ('win/desk.rs', 'if let Some(handled) = self.search_key(host, c, msg) {',
                    'if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_ESCAPE.0 as usize && self.search.reading_selection.get() { return false; }\n        if let Some(handled) = self.search_key(host, c, msg) {', 'first selection injection failed'),
    'folder-nested-repeat': ('win/search.rs', 'if k == VK_RETURN.0 && repeated(msg.lParam) {',
                             'if k == VK_RETURN.0 && repeated(msg.lParam) && !self.search.reading_selection.get() {',
                             'nested repeat lost or duplicated Enter'),
    'folder-route-escape': ('win/desk.rs', 'if let Some(handled) = self.search_key(host, c, msg) {',
                            'if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_ESCAPE.0 as usize && self.search.busy.get() { return false; }\n'
                            '        if let Some(handled) = self.search_key(host, c, msg) {', 'Esc fell through route'),
    'folder-required-repeat': ('win/workspace_tests.rs', '#[test]\nfn explorer_nested_enter_repeat()',
                               '#[cfg(any())]\nfn explorer_nested_enter_repeat()',
                               'Missing or duplicated mandatory test: win::workspace_tests::explorer_nested_enter_repeat'),
    'folder-lookup': ('win/explorer.rs', '&place.id(),',
                      '&FOLDERID_Documents,', 'wrong Shell request'),
    'folder-lookup-error': ('win/explorer.rs', 'if status.is_err() || pidl.is_null() {',
                            'if pidl.is_null() {', 'submitted after lookup failure'),
    'folder-id': ('win/explorer.rs', 'Self::Downloads => FOLDERID_Downloads,',
                  'Self::Downloads => FOLDERID_Documents,', 'wrong Shell request'),
    'folder-pidl': ('win/explorer.rs', 'lpIDList: pidl.cast(),',
                    'lpIDList: std::ptr::null_mut(),', 'wrong Shell request'),
    'folder-escape': ('win/search.rs', '&& !(k == VK_ESCAPE.0 && self.search.folder_pending.get())',
                      '', 'Esc submitted folder'),
    'folder-direct-escape': ('win/desk.rs', 'matches!(id, QUERY | RESULTS) && msg == WM_KEYDOWN',
                             'id == QUERY && msg == WM_KEYDOWN', 'direct Esc submitted folder: from_list=true'),
    'folder-query-blur': ('win/desk.rs', 'self.search.busy.get() || self.search.reading_selection.get()',
                          'self.search.reading_selection.get()', 'query blur revived folder'),
    'folder-early-blur': ('win/desk.rs', ' || self.search.reading_selection.get()',
                          '', 'early blur revived folder'),
    'folder-cancel-status': ('win/desk.rs', 'Outcome::Cancelled => return,',
                             'Outcome::Cancelled => "недоступно",', 'cancel reported as failure'),
    'folder-required': ('win/workspace_tests.rs', '#[test]\nfn explorer_query_focus_roundtrip()',
                        '#[cfg(any())]\nfn explorer_query_focus_roundtrip()',
                        'Missing or duplicated mandatory test: win::workspace_tests::explorer_query_focus_roundtrip'),
    'folder-recheck': ('win/explorer.rs', 'if !valid() {\n        return Outcome::Cancelled;\n    }\n    submit(&mut info)',
                       'submit(&mut info)', 'stale folder request'),
    'folder-blur': ('win/desk.rs', 'WM_KILLFOCUS | WM_SHOWWINDOW | WM_CAPTURECHANGED | WM_ENABLE | WM_CONTEXTMENU',
                    'WM_SHOWWINDOW | WM_CAPTURECHANGED | WM_ENABLE | WM_CONTEXTMENU', 'menu survived blur'),
    'folder-cancel': ('win/desk.rs', '&& self.search.gesture.get() == gesture', '', 'late cancellation ignored'),
    'folder-outcome': ('win/desk.rs', 'Outcome::Unconfirmed => "нет подтверждения"',
                       'Outcome::Unconfirmed => "запрос передан"', 'caption 213'),
    'notice-prior': ('win/notices.rs', 'let selected = send(list, LB_SETCURSEL, i, 0).0;',
                     'let before = self.selection(); let selected = send(list, LB_SETCURSEL, i, 0).0; '
                     'let row = if revision != n.revision() { Row { id: before.unwrap_or(row.id), ..row } } else {row};',
                     'prior selection displaced clicked row'),
    'notice-delete-first': ('win/notices.rs', 'rows.remove(i);', 'rows.remove(0);',
                            'direct delete lost new notice'),
    'notice-live-book': ('win/notices.rs', '(self.serial.get(), self.live_book.get())', '(self.serial.get(), None)', 'nested close left stale label'),
    'notice-select': ('win/notices.rs', 'self.sync_notices(token, Select::Keep(Some(row.id)), false);', 'self.sync_notices(token, Select::AfterRemoval(i), false);', 'nested selection changed source'),
    'notice-reentry': ('win/notices.rs', 'self.sync_notices(token, Select::Keep(selected), false);', 'n.busy.set(false);', 'assertion `left == right` failed: nested refresh missing'),
    'notice-gesture': ('win/notices.rs', 'selected == i as isize && n.gesture.get() == gesture', 'selected == i as isize', 'nested cancel acted'),
    'notice-rollback': ('win/notices.rs', 'for id in CHECK_RECEIPT..=SEARCH {', 'for id in TILE_RECEIPT..=SEARCH {', 'editor leaked into notices'),
    'notice-eviction': ('win/notices.rs', 'Select::Keep(id) => rows.iter().position(|r| Some(r.id) == id),', 'Select::Keep(id) => rows.iter().position(|r| Some(r.id) == id).or(rows.len().checked_sub(1)),', 'held delete removed neighbour'),
    'notice-missing': ('win/docs.rs', 'host.desk.notify_review(epoch, version);', 'let _ = (epoch, version);', 'expected unread count 1'),
    'notice-duplicate': ('win/docs.rs', 'host.desk.notify_review(epoch, version);', 'host.desk.notify_review(epoch, version); host.desk.notify_review(epoch, version);', 'expected unread count 1'),
    'notice-history': ('win/notices.rs', 'const LIMIT: usize = 20;', 'const LIMIT: usize = 21;', 'history not bounded'),
    'notice-cancel': ('win/desk.rs', 'self.notices.cancel_click();\n        self.search.cancel_click();',
                      'self.search.cancel_click();', 'cancelled notice click acted'),
    'notice-projection': ('win/notices.rs', 'n.revision() != revision || n.gesture.get() != gesture',
                          'n.revision() != revision', 'Enter followed the next row'),
    'notice-split': ('win/desk.rs', 'receiver != self.control(FEED)', 'receiver == HWND::default()',
                     'orphan UP opened a notice'),
    'notice-read': ('win/notices.rs', 'hit.unread = false;', 'hit.unread = true;', 'notice still unread'),
    'notice-noop': ('win/desk.rs', 'matches!(operation, Publish::Apply) && next.changed()', 'matches!(operation, Publish::Apply)', 'phantom settings notice'),
    'search-return': ('win/desk.rs', 'self.control(QUERY)\n        } else if self.notices.open.get()',
                      'self.control(BOOK)\n        } else if self.notices.open.get()', 'Enter opened a document with no hits'),
    'search-edit-focus': ('win/desk.rs', 'self.control(QUERY)\n        } else if self.notices.open.get()',
                          'self.control(RESULTS)\n        } else if self.notices.open.get()', 'expected search edit focus'),
    'search-closing': ('win/host.rs', 'None => e.role == Desk && self.desk.query_changed(wp, lp),',
                       'None => false,', 'closing swallowed query'),
    'book-closing': ('win/docs.rs', 'EN_CHANGE | EN_MAXTEXT | EN_ERRSPACE',
                     'EN_MAXTEXT | EN_ERRSPACE', 'stale review: v='),
    'book-closing-fault': ('win/docs.rs', 'EN_CHANGE | EN_MAXTEXT | EN_ERRSPACE',
                           'EN_CHANGE', 'input fault ignored:'),
    'search-split': ('win/desk.rs', 'receiver != self.control(RESULTS)', 'receiver == HWND::default()',
                     'split click opened document'),
    'search-root-up': ('win/desk.rs', 'self.outside_list_edge(root, msg);',
                       'if msg != WM_LBUTTONUP { self.outside_list_edge(root, msg); }', 'root release left press armed'),
    'search-queued-up': ('win/host.rs', 'self.desk.outside_list_edge(msg.hwnd, msg.message);',
                         'if msg.message != WM_LBUTTONUP { self.desk.outside_list_edge(msg.hwnd, msg.message); }',
                         'queued release left press armed'),
    'notice-child-up': ('win/desk.rs', 'self.outside_list_edge(c, msg);',
                        'if msg != WM_LBUTTONUP { self.outside_list_edge(c, msg); }', 'notice release: child'),
    'search-edit-up': ('win/search.rs', 'if !alive(c) || !subclass(c) {',
                       'if !alive(c) || (id == RESULTS && !subclass(c)) {', 'child release left search armed: 226'),
    'notice-button-up': ('win/desk.rs', 'self.outside_list_edge(c, msg);',
                         'self.outside_list_edge(c, msg); if msg == WM_LBUTTONUP && id == REMOVE { return Some(LRESULT(0)); }',
                         'button 231 lost click'),
    'notice-removed-selection': ('win/notices.rs', 'next = Select::AfterRemoval(i);',
                                 'next = Select::Keep(None);', 'nested removal lost selection'),
    'search-retry': ('win/mod.rs', 'for _ in 0..2 {\n        if move_to(c, r)',
                     'for _ in 0..(if c == child(parent, 201) { 1 } else { 2 }) {\n        if move_to(c, r)',
                     'single refusal lost retry'),
    'search-center': ('win/desk.rs', 'self.control(if self.available(FEED) { FEED } else { QUIET })',
                      'self.control(BOOK)', 'lost center on return'),
    'search-gesture': ('win/search.rs', '&& s.gesture.get() == gesture\n                    && focused() == list',
                       '&& focused() == list', 'cancelled search click acted'),
    'search-enter': ('win/search.rs', '|| self.search.gesture.get() != gesture', '', 'stale enter opened a different result'),
    'search-arrow': ('win/search.rs', 'self.select_result(host, list, next as usize);',
                     'send(list, LB_SETCURSEL, next as usize, 0);', 'stale arrow moved selection'),
    'search-refresh': ('win/search.rs', 's.dirty.set(true);', 's.dirty.set(!s.busy.get());', 'old query is still active'),
    'search-defer': ('win/search.rs', 'self.search.posted.replace(false) && self.search.dirty.get()',
                     'false', 'deferred results not current'),
    'search-hidden-change': ('win/search.rs', 's.dirty.set(s.busy.get());', '', 'stale search after rollback'),
    'search-rollback': ('win/search.rs', 'for id in CHECK_RECEIPT..=SPACES {',
                        'for id in TILE_RECEIPT..=SPACES {', 'editor leaked into search: 216'),
    'search-blank': ('win/raster.rs', 'id == 226 && child(root, 226) == c', 'id == 226 && child(root, 226) != c',
                     'search text absent from frame'),
    'search-case': ('win/search.rs', 'let query = query.to_lowercase();', 'let query = query.to_owned();',
                    'search did not narrow immediately'),
    'search-stale': ('win/host.rs', 'Activation::Search(Some(epoch)) => matches_epoch(epoch),', 'Activation::Search(Some(epoch)) => existing.is_none() || matches_epoch(epoch),',
                     'stale search reopened book'),
    'search-parent-cancel': ('win/desk.rs', 'self.search.cancel_click();\n        self.cancel_panel_key();', 'self.cancel_panel_key();',
                             'cancelled search click acted'),
    'search-successor': ('win/host.rs', 'Activation::Search(Some(epoch)) => matches_epoch(epoch),',
                         'Activation::Search(Some(_)) => existing.is_some(),', 'stale search followed successor'),
    'search-failed-launch': ('win/host.rs', '&& launching\n            && let Some(e) = target',
                             '&& launching && role != Receipt\n            && let Some(e) = target', 'failed receipt left a window'),
    'search-release': ('win/search.rs', 'prior == Some((i, target))', '(prior.is_none() || prior == Some((i, target)))',
                       'cancelled search click acted'),
    'search-setting': ('win/search.rs', '(ISLAND_EDGE, "Острова")', '(SYSTEM_EDGE, "Острова")',
                       'wrong search setting'),
    'space-dirty-move': ('win/spaces.rs', 'next.owner[w.role as usize] = slot;',
                         'next.owner[w.role as usize] = slot; if w.role == Book { unsafe { SendMessageW(child(w.h,105), windows::Win32::UI::Controls::EM_SETMODIFY, None, None); } }',
                         'lost dirty flag on desktop move'),
    'space-dirty-delete': ('win/spaces.rs', 'next.used &= !(1 << old.current);',
                           'next.used &= !(1 << old.current); if let Some(b) = self.entry(Book) { unsafe { SendMessageW(child(b.h,105), windows::Win32::UI::Controls::EM_SETMODIFY, None, None); } }',
                           'lost dirty flag on desktop delete'),
    'space-undo-failure': ('win/spaces.rs', 'self.restore_visibility();\n            false',
                           'self.restore_visibility(); if w.role == Book { unsafe { SendMessageW(child(w.h,105), windows::Win32::UI::Controls::EM_EMPTYUNDOBUFFER, None, None); } } false',
                           'lost undo after remote focus failure'),
    'space-filter': ('win/workspace.rs', 'host.live(e) && host.here(e)', 'host.live(e)', 'remote tasks exposed'),
    'space-confirm': ('win/spaces.rs', 'if !accepted {', 'if !accepted && !self.hidden {', 'delete ignored cancellation'),
    'space-migrate': ('win/spaces.rs', '*owner = 0;', '*owner = old.current;', 'deleted desk stranded open windows'),
    'space-pair': ('win/pair.rs', '|| self.remote_documents()', '|| (self.remote_documents() && !self.hidden())', 'paired across desktops'),
    'task-stale-release': ('win/workspace.rs', 'if !matched || !client_rect(c)',
                           'if (!matched && false) || !client_rect(c)',
                           'old right release closed new book'),
    'task-pair-close': ('win/host.rs', '1 if can_minimize => Some(Minimize),',
                        '1 if can_minimize => Some(Minimize), 1 => Some(Close),',
                        'paired minimize closed a clean window'),
    'task-nested': ('win/desk.rs', 'if self.workspace.menu_open.replace(true) {',
                    'if self.workspace.menu_open.replace(true) && false {',
                    'test win::workspace_tests::task_menu_rejects_reentry_and_replacement ... FAILED'),
    'task-discard': ('win/host.rs', 'let allowed = !dirty', 'let allowed = self.hidden || !dirty',
                     'test win::workspace_tests::task_menu_close_protects_pair_and_focus ... FAILED'),
    'task-no-minimize': ('win/workspace.rs', 'TaskAction::Minimize => host.minimize_task(&doc),',
                         'TaskAction::Minimize => true,',
                         'test win::steps::tests::glass_task_menu_round_trip ... FAILED'),
    'edit-errspace': ('win/docs.rs', 'if EDIT_OPERATION.get().is_some() {',
                      'if code == EN_MAXTEXT && EDIT_OPERATION.get().is_some() {',
                      'same EDIT confirmed after EN_ERRSPACE'),
    'frames-save': ('win/paint.rs', 'save_frames(dc) else {\n            return false;',
                    'save_frames(dc) else {\n            return true;', 'missing frame after GDI fault clip=false'),
    'frames-clip': ('win/paint.rs', 'frame_dc.clip_frames(islands) else {\n            return false;',
                    'frame_dc.clip_frames(islands) else {\n            return true;', 'missing frame after GDI fault clip=true'),
    'bands-result': ('win/glass.rs', 'render(&renderer.d2d, &mut renderer.desk, &mut part, dpi, draw)',
                     '{ let _ = render(&renderer.d2d, &mut renderer.desk, &mut part, dpi, draw); true }',
                     'second panel failure ignored'),
    'bands-restore': ('win/glass.rs', 'let level = self.1;', 'let level = std::mem::take(&mut self.1);',
                      'lost viewport after panel failure'),
    'bands-off': ('win/glass.rs', '|| !covers_client(client, plan)', '|| true', 'bound unused workspace'),
    'bands-stale': ('win/glass.rs', '|| !covers_client(client, plan)', '|| false', 'gap after stale plan'),
    'bands-fill': ('win/glass.rs', '&& super::paint::fill(dc, plan.work, rgb)',
                   '&& { let _ = super::paint::fill(dc, plan.work, rgb); true }', 'workspace fill failure ignored'),
    'bands-color': ('win/glass.rs', 'DESK.swap_bytes() >> 8', '(DESK.swap_bytes() >> 8) ^ 1',
                    'band pixels changed'),
    'cache-off': ('win/glass.rs', 'if entry.last != Some(key) {',
                  'if true {', 'identical button rerasterized'),
    'cache-focus': ('win/glass.rs', '            state,\n            hot,\n            selected,\n            minimized,',
                    '            state: 0, hot, selected, minimized,', 'stale focus in button'),
    'cache-minimized': ('win/glass.rs', '            selected,\n            minimized,\n        };',
                        '            selected, minimized: false,\n        };', 'stale button pixels 220'),
    'cache-partial': ('win/glass.rs', 'let scans = limited_lines(entry.id, scans);',
                      'let scans = scans;', 'limited copy counted as success'),
    'cache-origin': ('win/glass.rs', '            dest.left,',
                     '            if dest.left == 35 { 34 } else { dest.left },', 'clip leaked at'),
    'cache-short': ('win/glass.rs', 'area.dc.restore() && lines == h',
                    'area.dc.restore() && lines > 0', 'short button transfer accepted'),
    'island192': ('win/glass.rs','matches!(id, 201 | 218),',
                  'if dpi == 192.0 && id < 203 { id == 202 } else { matches!(id, 201 | 218) },','wrong glass glyph 201 dpi=192'),
    'book120': ('win/glass.rs','matches!(id, 201 | 218),',
                'matches!(id, 201 | 218) || (dpi == 120.0 && id == 202),','wrong glass glyph 202 dpi=120'),
    'tile144': ('win/glass.rs','matches!(id, 201 | 218),',
                'matches!(id, 201 | 218) && !(dpi == 144.0 && id == 218),','wrong glass glyph 218 dpi=144'),
    'late-gdi': ('win/raster.rs','pixels = pixels.and_then(|_| try_capture(app, role));',
                 'return try_capture(app, role).expect("fallback frame incomplete");','single GDI failure lost fallback frame'),
    'static-refused': ('win/raster.rs', ' || app.desk.static_failed.get() {', ' {',
                       'bad caption after GDI fault: fallback=false'),
    'child-refused': ('win/raster.rs', 'if !complete || app.desk.static_failed.get() {',
                      'if app.desk.static_failed.get() {', 'persistent child refusal produced frame'),
    'window-caption': ('win/glass.rs','canvas.label(label, r, style.ink);',
                       'if id != 221 { canvas.label(label, r, style.ink); }','absent window caption 221'),
    'nested-paint': ('win/glass.rs','Cache::Busy => {','Cache::Busy => {return false;','busy renderer rejected nested paint'),
    'return-source': ('win/desk.rs','if let Some((id, epoch)) = self.workspace.origin.get()',
                      'if let Some((id, epoch)) = self.workspace.origin.get() && false','lost launch control 218'),
    'selection-mark': ('win/workspace.rs','if selected && !paint::selection_mark(',
                       'if false && selected && !paint::selection_mark(','selection indistinguishable from press'),
    'unchecked-detach': ('win/composition.rs','detached?;', 'let _=detached;', 'unsafe GDI after cleanup failure'),
    'glass-stale-label': ('win/desk.rs','for id in RECEIPT..=BACK {\n            let c = self.control(id);',
                         'for id in RECEIPT..=BACK { if id == 211 { continue; } let c = self.control(id);','settings label not invalidated'),
    'glass-esc': ('win/workspace.rs','!editing && !tiles[','!tiles[','settings cancelled selection'),
    'glass-notch': ('win/glass.rs','BoxDip(r.0 + 6.0, y - 5.0, r.0 + 8.0, y + 5.0)',
                    'BoxDip(r.0 + 4.0, y - 5.0, r.0 + 6.0, y + 5.0)','focus touches selection'),
    'glass-gdi-cue': ('win/desk.rs','u8::from(minimized)','0','missing GDI minimized cue'),
    'glass-fill': ('win/raster.rs','if role == Role::Desk && painted.0 == -1 {','if false {','GDI failure accepted as frame'),
    'glass-swap': ('win/glass.rs','matches!(id, 201 | 218),',
                   'matches!(id, 202 | 219),','wrong glass glyph'),
    'glass-caption': ('win/glass.rs','canvas.label(label, r, style.ink);',
                      'if id != 219 { canvas.label(label, r, style.ink); }','missing glass caption 219'),
    'glass-disabled': ('win/desk.rs','if !self.using_glass() {','if true {','incomplete render backend'),
    'glass-press': ('win/raster.rs','draw.itemState.0 |= windows::Win32::UI::Controls::ODS_SELECTED.0;',
                    'draw.itemState.0 |= 0;', 'press missing'),
    'glass-no-recovery': ('win/raster.rs','if active && app.desk.glass_failed.get() {',
                          'if active && false {','incomplete render backend'),
    'glass-unmarked': ('win/desk.rs','self.workspace.selected.get() == Some(id),',
                       'false,','selection missing'),
    'stale-consent': ('win/docs.rs', 'super::renew_button(self.root.get(), ALLOW, subclass_button)',
                      'Some(self.control(ALLOW))', 'stale permission read new request'),
    'stale-enter': ('win/workspace.rs', 'super::super::renew_button(token.0, id, subclass).is_some()',
                    'alive(self.control(id))', 'queued Enter reached successor'),
    'pair-conflict': ('win/pair.rs', 'self.recover_frame() && self.restore_pair(Some(closing))',
                      'self.restore_pair(Some(closing))', 'stale compensation revived pair'),
    'late-size': ('win/desk.rs', 'self.layout_feedback(placed, editing, token);',
                  'self.layout_feedback(placed, editing, token); let before = client_rect(token.0);',
                  'stale layout after nested resize: 220, event 12'),
    'nested-size': ('win/desk.rs','if self.dpi.get() == dpi && before == client_rect(token.0) {',
                    'if true {','stale layout after nested resize'),
    'posted-permission': ('win/host.rs','if msg.message == WM_COMMAND\n            && msg.wParam.0 & 0xffff == 111',
                          'if false && msg.message == WM_COMMAND && msg.wParam.0 & 0xffff == 111', 'stale permission read new request'),
    'posted-allow-click': ('win/host.rs','if msg.message == BM_CLICK\n            && msg.hwnd != HWND::default()',
                           'if false && msg.message == BM_CLICK && msg.hwnd != HWND::default()', 'stale permission read new request'),
    'posted-click': ('win/host.rs','if msg.message == BM_CLICK\n            && let Some(desk)',
                     'if false && msg.message == BM_CLICK && let Some(desk)','queued panel click reached successor'),
    'no-warning': ('win/raster.rs','render_child(root, c, dc);',
                   'role == Role::Receipt && GetDlgCtrlID(c) == 109 || render_child(root, c, dc);',
                   'receipt ink mismatch: 109'),
    'focus-only': ('win/workspace.rs','self.select_tile(Some(peer));\n        }\n    }\n\n    pub(super) fn tile_menu',
                   '}\n    }\n\n    pub(super) fn tile_menu','arrow selection mismatch'),
    'late-launch': ('win/host.rs','let _ = unsafe { DestroyWindow(e.h) };', 'let _ = e.h;',
                    'late launch left a new window'),
    'blank-fields': ('win/raster.rs','render_child(root, c, dc);',
                     'role == Role::Receipt && matches!(GetDlgCtrlID(c), 103|104) || render_child(root, c, dc);',
                     'receipt ink mismatch: 103'),
    'blank-date': ('win/raster.rs','render_child(root, c, dc);',
                   'role == Role::Receipt && GetDlgCtrlID(c) == 104 || render_child(root, c, dc);',
                   'receipt ink mismatch: 104'),
    'refusal': ('win/host.rs','if self.hidden && self.deny_activation.get() {',
                'if self.hidden && self.deny_activation.get() { w.minimized.set(false);', 'refused switch restored book'),
    'focus-rollback': ('win/host.rs', 'self.pending_frame.set(Some(state));', 'let _ = state;', 'partial switch after focus refusal'),
    'lost-retry': ('win/host.rs', 'self.recover_frame();', 'self.recover_frame(); self.pending_frame.set(None);', 'missing recovery notice'),
    'lost-selection': ('win/desk.rs','let selection = self.workspace.selected.get();',
                       'let selection:Option<i32> = None;', 'hide rollback lost selection'),
    'direction': ('win/workspace.rs','if direction.0 as usize != key {',
                  'if false && direction.0 as usize != key {', 'arrow left axis or wrapped'),
    'narrow-gap': ('win/layout.rs','px(26 + 44 * offset)', 'px(26 + 40 * offset)', 'narrow tile gap'),
    'static-hit': ('win/steps.rs','matches!(id, 211..=215 | 222 | 223)', 'matches!(id, 211..=215)',
                   'caption swallowed background click: 222'),
    'tile-selection': ('win/workspace.rs', 'let selected = self.workspace.selected.get() == Some(id);', 'let selected = false;', 'tile state collapsed'),
    'tile-identity': ('win/workspace.rs', 'let doc = RECEIPT + index as i32;',
                      'let doc = RECEIPT + (1-index) as i32;', 'no matching glyph on labelled 201'),
    'panel-in-editor': ('win/layout.rs', 'p.extra[2..].fill(RECT::default());', '',
                        'workspace control inside editor: 220'),
    'single-opens': ('win/workspace.rs', 'if code == BN_DOUBLECLICKED {',
                      'if code == BN_CLICKED || code == BN_DOUBLECLICKED {',
                      'test win::workspace_tests::workspace_tiles_select_move_and_open ... FAILED'),
    'stale-frame': ('win/steps.rs', 'parts.next().and_then(|s| s.parse::<u32>().ok()) != Some(self.revision)',
                    'parts.next().is_none()', 'replayed input'),
    # Disable the tests, not the placement-failure fixture shared with workspace_tests.
    'missing-parity': ('win/parity.rs', '#[test]', '#[cfg(any())]',
                       'Missing or duplicated mandatory test: win::parity::'),
    'swapped-icons': ('win/paint.rs', 'if id == 201 {\n        let paper',
                      'if id == 202 {\n        let paper', 'glyph ID 201'),
    'lost-separate': ('model.rs', 'self.separate as u8,', '0,',
                      'test op03_exact_records_and_corruption ... FAILED'),
    'late-space': ('win/docs.rs', 'if bit == KEY_SPACE && !revoke_now {',
                   'if bit == KEY_SPACE {', 'Space held across timer permitted a result'),
    'cancel-apply': ('win/desk.rs', 'WM_CANCELMODE | WM_CLOSE => {\n                self.cancel_press();',
                     'WM_CANCELMODE | WM_CLOSE => {', 'cancelled Apply wrote settings'),
    'lost-generation': ('win/host.rs', 'self.activate_target(role, Activation::TaskHere(epoch))',
                        'self.activate_target(role, Activation::TaskHere(self.entry(role).map_or(epoch, |w|w.epoch)))', 'stale task activated successor'),
    'session-write': ('model.rs', 'if next.settings != self.saved.settings && !write(next.settings) {',
                      'if !write(next.settings) {', 'session-only change reached OP03'),
    'missing-steps': ('win/steps.rs', '#[cfg(test)]\nmod tests {',
                      '#[cfg(any())]\nmod tests {', 'Missing or duplicated mandatory test: win::steps::'),
    'sticky-frame': ('win/host.rs', 'e.frame_ok.set(true);', '', 'resize did not recover'),
}


def main():
    parser = argparse.ArgumentParser()
    for key in ('rust-bin', 'llvm-bin', 'registry'):
        parser.add_argument('--' + key, required=True, type=Path)
    opts = parser.parse_args()
    src = Path(__file__).absolute().parent
    target = src.parent / 'target'
    if not sys.flags.isolated or not sys.dont_write_bytecode or src.drive != 'F:' or src.resolve() != src:
        sys.exit('Expected F: and isolated Python -I -B')
    if Path(sys.executable).resolve().drive not in ('E:', 'F:') or Path.cwd() != src.parent:
        sys.exit('Unexpected interpreter or checkout')
    variables = 'HOME USERPROFILE TEMP TMP TMPDIR APPDATA LOCALAPPDATA XDG_CACHE_HOME'.split()
    if target.resolve(strict=True) != target or any(Path(os.environ[k]) != target for k in variables[:7]):
        sys.exit('Expected private environment under target')
    checked = runpy.run_path(str(src / 'build.py'))['checked']
    work = target / ('controls-' + secrets.token_hex(6))
    work.mkdir()
    private = work / 'target'
    private.mkdir()
    copy = work / 'rust'
    print('Controls:', work, flush=True)
    names = ['build.py', 'Cargo.toml', 'Cargo.lock', 'tests/contracts.rs']
    names.extend(f'tests/fixtures/{n}.bin' for n in ('a', 'b', 'future'))
    names.extend(f'src/{n}.rs' for n in ('lib', 'main', 'model', 'check_main'))
    names.extend(f'src/win/{n}.rs' for n in 'mod checks composition parity profile_test raster desk docs explorer glass host layout paint pair search spaces steps workspace workspace_tests notices notice_tests return_tests mixed_tests'.split())
    original = {name: checked(src / name).read_bytes() for name in names}
    for name, data in original.items():
        path = copy / name
        path.parent.mkdir(parents=True, exist_ok=True)
        checked(path.parent)
        with path.open('xb') as f:
            f.write(data)
    env = dict.fromkeys(variables, str(checked(private)))
    env['PATH'] = str(checked(Path(sys.executable)).parent)
    cmd = [sys.executable, '-I', '-B', '-S', '-X', 'utf8', str(copy / 'build.py'), '--mode', 'test']
    for key, path in vars(opts).items():
        cmd.extend(['--' + key.replace('_', '-'), str(checked(path))])
    with (work / 'run.log').open('x', encoding='utf-8') as report:
        def log(line):
            print(line, flush=True)
            print(line, file=report, flush=True)

        for name in sorted(original):
            print(hashlib.sha256(original[name]).hexdigest(), name, file=report)
        for case in ['original', *CASES, 'restored']:
            if case in CASES:
                module, before, after, required = CASES[case]
                name = 'src/' + module
                path = checked(copy / name)
                content = original[name].decode().replace('\r\n', '\n')
                expected_count = 10 if case == 'missing-parity' else 1
                if content.count(before) != expected_count:
                    sys.exit(f'{case}: ambiguous mutation')
                path.write_bytes(content.replace(before, after).encode())
            proc = subprocess.run(cmd, env=env, cwd=work, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, timeout=260)
            with (work / f'{case}.txt').open('xb') as f:
                f.write(proc.stdout)
            result = proc.stdout.decode('utf-8', 'replace')
            if case in CASES:
                path.write_bytes(original[name])
                if proc.returncode == 0 or required not in result or 'could not compile' in result:
                    sys.exit(f'{case}: expected refusal not verified. See {work}/{case}.txt')
                log(f'{case}: rejected ({proc.returncode}): {required}')
            else:
                if proc.returncode or 'Verified ' not in result:
                    sys.exit(f'{case}: baseline failed. See {work}/{case}.txt')
                log(f'{case}: {result.splitlines()[-1]}')
                if case == 'original':
                    key = re.search(r'rust-([a-f0-9]{12})[\\/]log-', result)[1]
                    cmd.extend(['--cache', key])
        if any(checked(root / k).read_bytes() != v for k,v in original.items() for root in (src, copy)):
            sys.exit('Source drift')
        log(f'Unchanged inputs; {len(CASES)} expected refusals')


if __name__ == '__main__':
    main()
