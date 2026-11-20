// Ilustrasi "reading desk at dawn" dari Arunika.figcraft (komponen 11314), dipakai di onboarding.
// Warna memakai token tema agar ikut berganti light dan dark. Diekspor dari data vektor figCraft.
export function ReadingDeskIllustration({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 300 176" aria-hidden="true" focusable="false">
      <defs>
        <clipPath id="readingDeskClip">
          <path d="M145 0H145A75 75 0 0 1 220 75V128A6 6 0 0 1 214 134H76A6 6 0 0 1 70 128V75A75 75 0 0 1 145 0Z"/>
        </clipPath>
      </defs>
      <path d="M145 0H145A75 75 0 0 1 220 75V128A6 6 0 0 1 214 134H76A6 6 0 0 1 70 128V75A75 75 0 0 1 145 0Z" fill="var(--dawn-subtle)"/>
      <g clipPath="url(#readingDeskClip)">
        <circle cx="145" cy="108" r="30" fill="var(--dawn-default)"/>
        <path d="M70 112C100 100 132 104 160 110C182 114 202 106 220 100L220 134L70 134L70 112Z" fill="var(--accent-hover)" opacity="0.5"/>
        <path d="M70 122C110 112 150 122 182 118C198 116 210 112 220 112L220 134L70 134L70 122Z" fill="var(--accent-default)"/>
        <rect x="143" y="0" width="4" height="134" fill="var(--accent-default)"/>
        <rect x="70" y="64" width="150" height="4" fill="var(--accent-default)"/>
      </g>
      <path d="M145 1.5H145A73.5 73.5 0 0 1 218.5 75V128A4.5 4.5 0 0 1 214 132.5H76A4.5 4.5 0 0 1 71.5 128V75A73.5 73.5 0 0 1 145 1.5Z" fill="none" stroke="var(--accent-default)" strokeWidth="3"/>
      <path d="M3 152H297A3 3 0 0 1 300 155V155A3 3 0 0 1 297 158H3A3 3 0 0 1 0 155V155A3 3 0 0 1 3 152Z" fill="var(--accent-on-subtle)"/>
      <path d="M96 152C104 140 124 136 148 142L148 152L96 152ZM148 142C172 136 192 140 200 152L148 152L148 142Z" fill="var(--bg-surface)" stroke="var(--accent-on-subtle)" strokeWidth="1.5" strokeLinejoin="round"/>
      <path d="M112 146C122 142 132 141 142 143M156 143C166 141 176 142 186 146" fill="none" stroke="var(--dawn-default)" strokeWidth="1.5" strokeLinecap="round"/>
      <path d="M229 128H245A3 3 0 0 1 248 131V144A8 8 0 0 1 240 152H234A8 8 0 0 1 226 144V131A3 3 0 0 1 229 128Z" fill="var(--bg-surface)"/>
      <path d="M229 128.75H245A2.25 2.25 0 0 1 247.25 131V144A7.25 7.25 0 0 1 240 151.25H234A7.25 7.25 0 0 1 226.75 144V131A2.25 2.25 0 0 1 229 128.75Z" fill="none" stroke="var(--accent-on-subtle)" strokeWidth="1.5"/>
      <path d="M248 133C255 133 256 144 248 145" fill="none" stroke="var(--accent-on-subtle)" strokeWidth="1.5" strokeLinecap="round"/>
      <path d="M233 122C230 117 236 114 233 108M241 122C238 117 244 114 241 108" fill="none" stroke="var(--text-tertiary)" strokeWidth="1.5" strokeLinecap="round"/>
      <path d="M42 146H82A2 2 0 0 1 84 148V148A2 2 0 0 1 82 150H42A2 2 0 0 1 40 148V148A2 2 0 0 1 42 146Z" fill="var(--dawn-default)"/>
    </svg>
  );
}
