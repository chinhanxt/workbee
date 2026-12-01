// Biểu tượng Workbee dùng chung cho cửa sổ chính và các cửa sổ nhỏ (Khay, Cài đặt).
import type { JSX } from "preact";

/** Biểu tượng Workbee: con ong trong ô lục giác tổ ong (vàng Google). */
export function BrandMark(): JSX.Element {
  return (
    <svg class="brand__mark" viewBox="0 0 40 40" aria-hidden="true">
      <path
        fill="#fbbc04"
        d="M17.5 2.9a5 5 0 0 1 5 0l11.6 6.7a5 5 0 0 1 2.5 4.33v13.4a5 5 0 0 1-2.5 4.33L22.5 38.3a5 5 0 0 1-5 0L5.9 31.66a5 5 0 0 1-2.5-4.33v-13.4a5 5 0 0 1 2.5-4.33Z"
      />
      <ellipse cx="15.6" cy="15.4" rx="4.2" ry="3" fill="#fff" transform="rotate(-35 15.6 15.4)" />
      <ellipse cx="23.6" cy="14.2" rx="4.2" ry="3" fill="#fff" transform="rotate(25 23.6 14.2)" />
      <g transform="rotate(-30 20 22.5)">
        <rect x="13" y="18" width="14" height="9" rx="4.5" fill="#202124" />
        <rect x="17.2" y="18" width="2.2" height="9" fill="#fbbc04" />
        <rect x="21.6" y="18" width="2.2" height="9" fill="#fbbc04" />
      </g>
    </svg>
  );
}
