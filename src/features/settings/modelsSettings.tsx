// Settings > Models & runtimes (layar 16): runtime LM Studio, pilihan model, dan context window
// (SET-01 sampai SET-06). Ollama, Speech, dan Transcription terkunci sampai v2.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { Modal } from "../../components/modal";
import { ModelPicker } from "../../components/modelPicker";
import { StatusBadge } from "../../components/statusBadge";
import { statusTone } from "../../lib/runtime";
import { tauriApi, type runtimeOverview, type runtimeSettings } from "../../lib/tauriApi";
import styles from "./modelsSettings.module.css";

const contextWindows = [4096, 8192, 16384, 32768];

type modelsSettingsProps = {
  runtime: runtimeOverview | null;
  onRuntimeChange: (runtime: runtimeOverview) => void;
  managedRuntime?: boolean;
};

function LockedRow({ title, detail }: { title: string; detail: string }) {
  return (
    <LockedFeature>
      <div className={styles.row}>
        <div className={styles.rowText}>
          <p className={styles.rowTitle}>{title}</p>
          <p className={styles.rowDetail}>{detail}</p>
        </div>
        <span className={styles.lock}>
          <Icon name="lock" size={16} />
        </span>
      </div>
    </LockedFeature>
  );
}

export function ModelsSettings({ runtime, onRuntimeChange, managedRuntime = false }: modelsSettingsProps) {
  const { t, i18n } = useTranslation();
  const [url, setUrl] = useState(runtime?.baseUrl ?? "");
  const [checking, setChecking] = useState(false);
  const [pendingEmbedding, setPendingEmbedding] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (runtime) setUrl(runtime.baseUrl);
  }, [runtime?.baseUrl]);

  if (!runtime) return null;

  const save = async (patch: Partial<runtimeSettings>, base: runtimeOverview = runtime) => {
    setError(null);
    try {
      const settings = await tauriApi.saveRuntimeSettings({ ...base.settings, ...patch }, false);
      onRuntimeChange({ ...base, settings });
    } catch (reason) {
      setError(t("settings.models.saveError", { error: String(reason) }));
    }
  };

  // Retry memeriksa URL yang diketik; URL baru disimpan hanya jika LM Studio menjawab di sana.
  const retry = async () => {
    setChecking(true);
    setError(null);
    try {
      const next = await tauriApi.probeRuntimeUrl(url);
      if (next.status === "connected" && next.baseUrl !== next.settings.baseUrl) {
        await save({ baseUrl: next.baseUrl }, next);
      } else {
        onRuntimeChange(next);
      }
    } catch (reason) {
      setError(String(reason));
    } finally {
      setChecking(false);
    }
  };

  const chat = runtime.chatModels.find((model) => model.key === runtime.settings.chatModel);
  // SET-04: batasnya context instance yang sedang dimuat, atau max_context_length jika belum dimuat.
  // Jika Arunika yang memuat model, model dimuat ulang dengan context baru, jadi batasnya max_context_length.
  const limit = chat ? (managedRuntime ? chat.maxContextLength : (chat.loadedContextLength ?? chat.maxContextLength)) : null;
  const connected = runtime.status === "connected";

  return (
    <>
      <p className={styles.subtitle}>{t("settings.models.subtitle")}</p>

      <h2 className={styles.section}>{t("settings.models.runtimes")}</h2>
      <div className={styles.card}>
        <div className={styles.row}>
          <div className={styles.rowText}>
            <p className={styles.rowTitle}>{t("runtime.lmStudio")}</p>
            <p className={styles.rowDetail}>{t("settings.models.lmStudioDetail")}</p>
          </div>
          <StatusBadge tone={statusTone[runtime.status]} label={t(`runtime.status.${runtime.status}`)} />
          <Button icon="refresh" onClick={retry} disabled={checking}>
            {t("settings.models.retry")}
          </Button>
          <label className={styles.urlField}>
            <Icon name="link" size={18} />
            <input
              aria-label={t("settings.models.urlLabel")}
              value={url}
              spellCheck={false}
              onChange={(event) => setUrl(event.target.value)}
              onKeyDown={(event) => event.key === "Enter" && void retry()}
            />
          </label>
        </div>
        <LockedRow title={t("runtime.ollama")} detail={t("settings.models.ollamaDetail")} />
      </div>
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      {!connected && (
        <p className={styles.help}>
          {runtime.status === "notFound"
            ? t("runtime.notFoundHelp")
            : t("runtime.errorHelp", { message: runtime.message ?? "" })}
        </p>
      )}

      <h2 className={styles.section}>{t("settings.models.models")}</h2>
      <div className={styles.card}>
        <div className={styles.row}>
          <div className={styles.rowText}>
            <p className={styles.rowTitle}>{t("settings.models.chatModel")}</p>
            <p className={styles.rowDetail}>{t("settings.models.chatModelDetail")}</p>
          </div>
          <ModelPicker
            label={t("settings.models.chatModel")}
            models={runtime.chatModels}
            value={runtime.settings.chatModel}
            onChange={(chatModel) => void save({ chatModel })}
            runtimeLabel={t("runtime.lmStudio")}
            connected={connected}
            disabled={!connected}
          />
        </div>
        <div className={styles.row}>
          <div className={styles.rowText}>
            <p className={styles.rowTitle}>{t("settings.models.embeddingModel")}</p>
            <p className={styles.rowDetail}>{t("settings.models.embeddingModelDetail")}</p>
          </div>
          <ModelPicker
            label={t("settings.models.embeddingModel")}
            models={runtime.embeddingModels}
            value={runtime.settings.embeddingModel}
            onChange={setPendingEmbedding}
            runtimeLabel={t("runtime.lmStudio")}
            connected={connected}
            disabled={!connected}
          />
        </div>
        <LockedRow title={t("settings.models.speech")} detail={t("settings.models.speechDetail")} />
        <LockedRow title={t("settings.models.transcription")} detail={t("settings.models.transcriptionDetail")} />
      </div>

      <h2 className={styles.section}>{t("settings.models.generation")}</h2>
      <div className={styles.card}>
        <div className={styles.row}>
          <div className={styles.rowText}>
            <p className={styles.rowTitle}>{t("settings.models.contextWindow")}</p>
            <p className={styles.rowDetail}>
              {limit
                ? t("settings.models.contextDetail", { limit: new Intl.NumberFormat(i18n.language).format(limit) })
                : t("settings.models.contextDetailUnknown")}
            </p>
          </div>
          <div role="radiogroup" aria-label={t("settings.models.contextWindow")} className={styles.segmented}>
            {contextWindows.map((size) => (
              <button
                key={size}
                type="button"
                role="radio"
                aria-checked={runtime.settings.contextWindow === size}
                className={runtime.settings.contextWindow === size ? styles.segmentActive : styles.segment}
                disabled={limit !== null && size > limit}
                onClick={() => void save({ contextWindow: size })}
              >
                {`${size / 1024}K`}
              </button>
            ))}
          </div>
        </div>
      </div>

      {pendingEmbedding && (
        <Modal
          title={t("settings.models.changeEmbeddingTitle")}
          onClose={() => setPendingEmbedding(null)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setPendingEmbedding(null)}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                onClick={async () => {
                  const embeddingModel = pendingEmbedding;
                  setPendingEmbedding(null);
                  await save({ embeddingModel });
                }}
              >
                {t("settings.models.changeEmbeddingConfirm")}
              </Button>
            </>
          }
        >
          <p>{t("settings.models.changeEmbeddingBody")}</p>
        </Modal>
      )}
    </>
  );
}
