import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import { Icon } from "../components/Icon";
import { useHeadingFocus } from "../components/hooks";
import { Footer } from "../components/Shell";
import { errorKey } from "../lib/errors";

export type StartBanner = { kind: "noPst"; folder: string } | { kind: "error"; code: string };

interface Props {
  banner: StartBanner | null;
  onAddFiles: () => void;
  onAddFolder: () => void;
}

/** Files: kosong (§4.1), termasuk folder tanpa PST dan folder yang tidak bisa dibaca. */
export function StartScreen({ banner, onAddFiles, onAddFolder }: Props) {
  const { t } = useTranslation();
  const h1 = useHeadingFocus();
  const bannerRef = useRef<HTMLDivElement>(null);
  const addFiles = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (banner) bannerRef.current?.focus();
  }, [banner]);

  return (
    <>
      <main>
        <div className="start">
          {banner && (
            <div className="banner err" role="alert" tabIndex={-1} ref={bannerRef}>
              <Icon name="err" />
              <div style={{ flex: 1 }}>
                {banner.kind === "noPst" ? (
                  <>
                    <b>{t("start.noPst.title")}</b>
                    {t("start.noPst.body", { folder: banner.folder })}
                  </>
                ) : (
                  <>
                    <b>{t("start.folderError.title")}</b>
                    {t(errorKey(banner.code))}
                  </>
                )}
              </div>
              <button type="button" className="btn sm" onClick={onAddFolder}>
                {t("start.chooseAnotherFolder")}
              </button>
            </div>
          )}
          <h1 tabIndex={-1} ref={h1} style={banner ? { marginTop: 24 } : undefined}>
            {t("start.title")}
          </h1>
          <p className="lead">{t("start.lead")}</p>
          <div className="cards">
            <button type="button" className="card" onClick={onAddFiles} ref={addFiles}>
              <span className="ic" aria-hidden="true">
                <Icon name="file" />
              </span>
              <strong>{t("start.addFiles.title")}</strong>
              <span className="muted">{t("start.addFiles.body")}</span>
            </button>
            <button type="button" className="card" onClick={onAddFolder}>
              <span className="ic" aria-hidden="true">
                <Icon name="folder" />
              </span>
              <strong>{t("start.addFolder.title")}</strong>
              <span className="muted">{t("start.addFolder.body")}</span>
            </button>
          </div>
          <p className="offline">
            <Icon name="shield" />
            {t("start.offline")}
          </p>
        </div>
      </main>
      <Footer hint={t("start.footer.hint")}>
        <button type="button" className="btn primary" disabled>
          {t("common.next")}
        </button>
      </Footer>
    </>
  );
}
