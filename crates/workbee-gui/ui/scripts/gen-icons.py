#!/usr/bin/env python3
"""Sinh src/app/icons.ts từ danh sách tên Material Symbols (Rounded). Thêm icon: thêm tên vào NAMES rồi chạy lại."""
import os
import sys

NAMES = """home description table_chart translate edit_note dataset mail fact_check library_books picture_as_pdf
document_scanner difference drive_file_rename build_circle swap_horiz settings search menu close upload_file
folder_open add delete check check_circle error warning info open_in_new folder
download content_copy play_arrow stop refresh arrow_back keyboard_arrow_down more_vert drag_indicator arrow_upward
arrow_downward undo tune lock lock_open visibility visibility_off format_size format_line_spacing rotate_right
format_list_numbered toc title cleaning_services format_quote shield badge calendar_month functions merge
call_split compress image branding_watermark text_snippet numbers person sort_by_alpha call cake
content_paste find_replace history light_mode dark_mode computer chevron_right schedule task_alt done_all
hourglass_empty font_download extension inventory_2 print crop_16_9 crop_portrait format_paint spellcheck upload
contrast keyboard_command_key segment view_column splitscreen_right note_stack checklist draft text_fields arrow_forward
close_small edit_document playlist_add filter_list sort table_rows view_week splitscreen rotate_left crop
layers opacity zoom_in zoom_out photo_size_select_large call_merge vertical_split post_add playlist_remove remove
file_copy folder_zip audio_file video_file movie music_note archive unarchive photo_library aspect_ratio
high_quality speed content_cut language menu_book bug_report security verified_user pest_control admin_panel_settings
terminal save edit event person_search group pin tag format_list_bulleted find_in_page
compare_arrows track_changes label drag_handle pause replay bolt notifications open_in_full close_fullscreen
format_color_text water_drop text_rotate_up stacks table grid_on account_tree subject short_text wrap_text
format_align_center format_align_left format_bold format_italic article contract receipt_long assignment request_quote stylus_note
signature approval healing
wand_stars star_shine mic graphic_eq summarize forum contacts contact_page record_voice_over subtitles speech_to_text
rate_review quick_reference_all reply chat document_search memory hard_drive delete_forever manage_search slideshow
""".split()

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASE = os.path.join(ROOT, "node_modules/@material-symbols/svg-400/rounded")


def ident(name: str) -> str:
    # WHY tiền tố: tên icon có thể trùng từ khoá JS (delete, import...) hoặc bắt đầu bằng số.
    return "ic" + "".join(p.capitalize() for p in name.split("_"))


missing = [n for n in NAMES if not os.path.exists(os.path.join(BASE, n + ".svg"))]
if missing:
    sys.exit(f"Không có icon: {missing}")
lines = [
    "// Icon Material Symbols (Rounded, 400) của Google, nhúng dạng SVG. File này sinh bởi scripts/gen-icons.py.",
    "",
]
lines += [f'import {ident(n)} from "@material-symbols/svg-400/rounded/{n}.svg?raw";' for n in NAMES]
lines += ["", "export const ICONS = {"] + [f"  {n}: {ident(n)}," for n in NAMES] + ["} as const;", ""]
lines += ["export type IconName = keyof typeof ICONS;", ""]
with open(os.path.join(ROOT, "src/app/icons.ts"), "w", encoding="utf-8") as f:
    f.write("\n".join(lines))
print(f"{len(NAMES)} icon")
