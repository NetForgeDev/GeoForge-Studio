<script module lang="ts">
  let logoSeq = 0;
</script>

<script lang="ts">
  let { size = 36 }: { size?: number } = $props();
  const uid = ++logoSeq;
</script>

<svg
  xmlns="http://www.w3.org/2000/svg"
  viewBox="0 0 512 512"
  width={size}
  height={size}
  class="shrink-0 drop-shadow-sm"
  aria-label="GeoForge Studio"
>
  <defs>
    <radialGradient id="gf-bg-{uid}" cx="28%" cy="18%" r="85%">
      <stop offset="0%" stop-color="#172554" />
      <stop offset="52%" stop-color="#0b1120" />
      <stop offset="100%" stop-color="#02040a" />
    </radialGradient>
    <linearGradient id="gf-rim-{uid}" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#38bdf8" stop-opacity="0.8" />
      <stop offset="50%" stop-color="#6366f1" stop-opacity="0.5" />
      <stop offset="100%" stop-color="#0ea5e9" stop-opacity="0.3" />
    </linearGradient>
    <linearGradient id="gf-pin-{uid}" x1="15%" y1="10%" x2="85%" y2="95%">
      <stop offset="0%" stop-color="#38bdf8" />
      <stop offset="55%" stop-color="#3b82f6" />
      <stop offset="100%" stop-color="#8b5cf6" />
    </linearGradient>
  </defs>
  <rect x="20" y="20" width="472" height="472" rx="116" fill="url(#gf-bg-{uid})" />
  <rect x="26" y="26" width="460" height="460" rx="110" fill="none" stroke="url(#gf-rim-{uid})" stroke-width="10" />
  <polygon
    points="256,88 398,170 398,338 256,420 114,338 114,170"
    fill="none"
    stroke="url(#gf-rim-{uid})"
    stroke-width="8"
    stroke-linejoin="round"
    opacity="0.6"
  />
  <ellipse
    cx="256"
    cy="288"
    rx="144"
    ry="44"
    transform="rotate(-14 256 288)"
    fill="none"
    stroke="#38bdf8"
    stroke-opacity="0.65"
    stroke-width="12"
  />
  <path
    d="M256 116 C194 116 148 160 148 218 C148 284 226 352 249 382 C253 387 259 387 263 382 C286 352 364 284 364 218 C364 160 318 116 256 116 Z"
    fill="url(#gf-pin-{uid})"
  />
  <circle cx="256" cy="216" r="52" fill="#091124" />
  <circle cx="256" cy="216" r="22" fill="#38bdf8" />
  <circle cx="256" cy="216" r="9" fill="#f8fafc" />
</svg>