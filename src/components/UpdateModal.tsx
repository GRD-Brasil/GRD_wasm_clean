import React from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { formatBytes, Lang, STRINGS } from "../i18n";
import { UpdateInfo, UpdateProgress } from "../types";
import { CloseIcon } from "./Icons";

interface Props {
  update: UpdateInfo;
  lang: Lang;
  installing: boolean;
  progress: UpdateProgress | null;
  error: string | null;
  onDismiss: () => void;
  onInstall: () => void;
}

/**
 * Safe minimal Markdown renderer for GitHub Release changelogs (no raw HTML injection).
 */
function renderInline(text: string): React.ReactNode[] {
  const parts = text.split(/(`[^`]+`|\*\*[^*]+\*\*)/g);
  return parts.map((part, i) => {
    if (part.startsWith("`") && part.endsWith("`") && part.length > 2) {
      return <code key={i}>{part.slice(1, -1)}</code>;
    }
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
      return <strong key={i}>{part.slice(2, -2)}</strong>;
    }
    return <React.Fragment key={i}>{part}</React.Fragment>;
  });
}

function renderChangelog(body: string, fallback: string): React.ReactNode {
  const source = body.trim() || fallback;
  const lines = source.split(/\r?\n/);
  const blocks: React.ReactNode[] = [];
  let listItems: string[] = [];

  const flushList = (key: string) => {
    if (listItems.length > 0) {
      blocks.push(
        <ul key={key}>
          {listItems.map((item, idx) => (
            <li key={idx}>{renderInline(item)}</li>
          ))}
        </ul>
      );
      listItems = [];
    }
  };

  lines.forEach((rawLine, idx) => {
    const line = rawLine.trim();
    if (!line) {
      flushList(`ul-${idx}`);
      return;
    }
    if (/^#{1,4}\s+/.test(line)) {
      flushList(`ul-${idx}`);
      blocks.push(<h4 key={`h-${idx}`}>{line.replace(/^#{1,4}\s+/, "")}</h4>);
      return;
    }
    if (/^[-*•]\s+/.test(line)) {
      listItems.push(line.replace(/^[-*•]\s+/, ""));
      return;
    }
    flushList(`ul-${idx}`);
    blocks.push(<p key={`p-${idx}`}>{renderInline(line)}</p>);
  });

  flushList("ul-end");
  return blocks;
}

export function UpdateModal({
  update,
  lang,
  installing,
  progress,
  error,
  onDismiss,
  onInstall,
}: Props) {
  const t = STRINGS[lang];
  const hasExe = Boolean(update.download_url);

  let statusCopy = "";
  if (installing && progress) {
    if (progress.stage === "verifying") {
      statusCopy = t.updateVerifying;
    } else if (progress.stage === "applying") {
      statusCopy = t.updateApplying;
    } else {
      statusCopy = t.updateDownloading(
        progress.percent,
        formatBytes(progress.downloaded),
        progress.total ? formatBytes(progress.total) : null
      );
    }
  } else if (installing) {
    statusCopy = t.updateDownloading(null, "0 B", null);
  }

  async function handleOpenRelease() {
    try {
      await openUrl(update.release_url);
    } catch {
      // Ignore opener error
    }
  }

  return (
    <div className="modal-backdrop">
      <div className="modal update-modal">
        <button
          type="button"
          className="modal-close"
          onClick={onDismiss}
          disabled={installing}
          aria-label={t.close}
        >
          <CloseIcon />
        </button>

        <h3>{t.updateModalTitle}</h3>

        <div className="version-transition">
          <span className="version-old">v{update.current_version}</span>
          <span>→</span>
          <span className="version-new">v{update.latest_version}</span>
          {update.asset_size ? (
            <span className="version-old">· {formatBytes(update.asset_size)}</span>
          ) : null}
        </div>

        <p className="changelog-label">{t.updateChangelogLabel}</p>
        <div className="changelog-box">
          {renderChangelog(update.changelog, t.updateNoChangelog)}
        </div>

        {!hasExe ? <p className="banner warn" style={{ marginTop: "0.75em", marginBottom: 0 }}>{t.updateNoExeAsset}</p> : null}

        {error ? (
          <p className="banner warn" style={{ marginTop: "0.75em", marginBottom: 0 }}>
            {error}
          </p>
        ) : null}

        {installing ? (
          <div className="progress-wrap">
            <p style={{ margin: 0 }}>{statusCopy}</p>
            <div className="progress-track">
              <div
                className="progress-fill"
                style={{ width: `${progress?.percent ?? 15}%` }}
              />
            </div>
          </div>
        ) : null}

        <div className="modal-actions">
          <button
            type="button"
            className="ghost-btn"
            onClick={onDismiss}
            disabled={installing}
          >
            {t.updateLater}
          </button>

          {hasExe ? (
            <button
              type="button"
              className="accent-btn"
              onClick={onInstall}
              disabled={installing}
            >
              {installing ? t.working : t.updateNow}
            </button>
          ) : (
            <button
              type="button"
              className="accent-btn"
              onClick={handleOpenRelease}
            >
              {t.updateOpenGithub}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
