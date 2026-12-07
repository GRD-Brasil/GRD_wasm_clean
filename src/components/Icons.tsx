export function BrandMark() {
  return (
    <svg className="brand-mark" viewBox="0 0 128 96" aria-hidden="true">
      <rect width="128" height="96" rx="20" fill="#141414" />
      <rect y="82" width="128" height="14" rx="4" fill="#e23b2e" />
      <g fill="#f7f7f7">
        <path d="M41 21 L18 44 L41 67 L48 60 L32 44 L48 28 Z" />
        <path d="M87 21 L110 44 L87 67 L80 60 L96 44 L80 28 Z" />
      </g>
      <path
        d="M64 16 L68.5 36 L81 44 L81 49 L68 45.5 L67.5 60 L74 65 L74 69 L64 66.5 L54 69 L54 65 L60.5 60 L60 45.5 L47 49 L47 44 L59.5 36 Z"
        fill="#e23b2e"
      />
    </svg>
  );
}

export function ActionIcon({ id }: { id: string }) {
  if (id === "shaders") {
    return (
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path
          fill="currentColor"
          d="M3 4h18a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1h-6v2h2v1.5H7V19h2v-2H3a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zm1 2v9h16V6H4z"
        />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path
        fill="currentColor"
        d="M8.7 6.3 3.5 12l5.2 5.7 1.5-1.4L6.4 12l3.8-4.3-1.5-1.4zm6.6 0-1.5 1.4L17.6 12l-3.8 4.3 1.5 1.4L20.5 12l-5.2-5.7z"
      />
    </svg>
  );
}

export function CheckIcon() {
  return (
    <svg viewBox="0 0 12 12" aria-hidden="true">
      <path
        d="M2.2 6.2 4.8 8.8 9.8 3.2"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
      />
    </svg>
  );
}

export function CloseIcon() {
  return (
    <svg viewBox="0 0 12 12" aria-hidden="true">
      <path
        d="M2.4 2.4 9.6 9.6M9.6 2.4 2.4 9.6"
        stroke="currentColor"
        strokeWidth="2"
        fill="none"
      />
    </svg>
  );
}
