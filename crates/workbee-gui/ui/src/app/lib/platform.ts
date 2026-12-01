// Nhận biết máy Mac để hiện phím tắt và lời hướng dẫn đúng thói quen người dùng.
export const IS_MAC: boolean = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent);

/** Nhãn phím tắt mở ô tìm kiếm: ⌘ K trên Mac, Ctrl K nơi khác. */
export const SEARCH_SHORTCUT: string = IS_MAC ? "⌘ K" : "Ctrl K";
