// Langkah onboarding kedua: menghubungkan LM Studio dan memilih chat model serta embedding model.
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { ModelPicker } from "../../components/modelPicker";
import { StatusBadge } from "../../components/statusBadge";
import { defaultModel, hostOf, statusTone } from "../../lib/runtime";
import { tauriApi, type runtimeOverview } from "../../lib/tauriApi";
import styles from "./onboardingScreen.module.css";

// Jeda deteksi ulang saat LM Studio belum terhubung.
const redetectMs = 5000;

type modelStepProps = { onBack: () => void; onFinished: () => void };

// Langkah pemilihan runtime dan model.
export function ModelStep({ onBack, onFinished }: modelStepProps) {
  const { t } = useTranslation();
  const [runtime, setRuntime] = useState<runtimeOverview | null>(null);
  const [chatModel, setChatModel] = useState<string | null>(null);
  const [embeddingModel, setEmbeddingModel] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const triedStart = useRef(false);

  // Mendeteksi LM Studio, menyalakan servernya sekali jika belum menyala, lalu memilih model bawaan.
  const detect = useCallback(async () => {
    setChecking(true);
    try {
      let next = await tauriApi.detectRuntime();
      if (next.status === "notFound" && !triedStart.current) {
        triedStart.current = true;
        setRuntime(next);
        setStarting(true);
        const started = await tauriApi.startRuntimeServer().catch(() => false);
        setStarting(false);
        if (started) next = await tauriApi.detectRuntime();
      }
      setRuntime(next);
      setChatModel((current) => defaultModel(next.chatModels, current ?? next.settings.chatModel));
      setEmbeddingModel((current) => defaultModel(next.embeddingModels, current ?? next.settings.embeddingModel));
    } catch (reason) {
      setError(String(reason));
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    void detect();
  }, [detect]);

  const connected = runtime?.status === "connected";
  useEffect(() => {
    if (!runtime || connected) return;
    const timer = window.setInterval(() => void detect(), redetectMs);
    return () => window.clearInterval(timer);
  }, [runtime, connected, detect]);

  const noEmbedding = connected && runtime?.embeddingModels.length === 0;
  const canContinue = connected && !!chatModel && !!embeddingModel && !saving;

  // Menyimpan pilihan model lalu lanjut ke langkah berikutnya.
  const finish = async () => {
    if (!runtime || !chatModel || !embeddingModel) return;
    setSaving(true);
    setError(null);
    try {
      await tauriApi.saveRuntimeSettings(
        { baseUrl: runtime.baseUrl, chatModel, embeddingModel, contextWindow: runtime.settings.contextWindow },
        false,
      );
      onFinished();
    } catch (reason) {
      setError(t("onboarding.saveError", { error: String(reason) }));
    } finally {
      setSaving(false);
    }
  };

  const detail = !runtime
    ? ""
    : connected
      ? t("runtime.modelCount", {
          host: hostOf(runtime.baseUrl),
          count: runtime.chatModels.length + runtime.embeddingModels.length,
        })
      : starting
        ? t("runtime.startingHelp")
        : runtime.status === "notFound"
          ? t("runtime.notFoundHelp")
        : t("runtime.errorHelp", { message: runtime.message ?? "" });

  return (
    <>
      <div className={styles.heading}>
        <h2 className={styles.title}>{t("onboarding.modelTitle")}</h2>
        <p className={styles.description}>{t("onboarding.modelDescription")}</p>
      </div>

      <div className={styles.runtimes}>
        <div className={styles.runtimeSelected}>
          <span className={styles.runtimeRow}>
            <span className={styles.radioOn} aria-hidden="true" />
            <span className={styles.runtimeName}>{t("runtime.lmStudio")}</span>
            {runtime && (
              <StatusBadge
                tone={statusTone[runtime.status]}
                label={starting ? t("runtime.status.starting") : t(`runtime.status.${runtime.status}`)}
              />
            )}
          </span>
          <span className={styles.runtimeDetail}>{detail}</span>
        </div>
        <LockedFeature className={styles.runtimeLockedWrap}>
          <div className={styles.runtimeOption}>
            <span className={styles.runtimeRow}>
              <span className={styles.radioOff} aria-hidden="true" />
              <span className={styles.runtimeName}>{t("runtime.ollama")}</span>
              <span className={styles.runtimeLock}>
                <Icon name="lock" size={14} />
              </span>
            </span>
          </div>
        </LockedFeature>
      </div>

      <div className={styles.fields}>
        <span className={styles.fieldLabel}>{t("onboarding.chatModel")}</span>
        <ModelPicker
          variant="field"
          icon="cpu"
          label={t("onboarding.chatModel")}
          models={runtime?.chatModels ?? []}
          value={chatModel}
          onChange={setChatModel}
          disabled={!connected}
        />
        <span className={styles.fieldLabel}>{t("onboarding.embeddingModel")}</span>
        <ModelPicker
          variant="field"
          icon="link"
          label={t("onboarding.embeddingModel")}
          models={runtime?.embeddingModels ?? []}
          value={embeddingModel}
          onChange={setEmbeddingModel}
          disabled={!connected || noEmbedding}
        />
      </div>

      {connected && (
        <p className={noEmbedding ? styles.warning : styles.hint}>
          <Icon name={noEmbedding ? "alert" : "info"} size={18} />
          {noEmbedding ? t("onboarding.noEmbeddingHint") : t("onboarding.missingModelHint")}
        </p>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}

      <div className={styles.footer}>
        <Button variant="ghost" icon="chevronLeft" onClick={onBack} disabled={saving}>
          {t("common.back")}
        </Button>
        <span className={styles.footerSpacer} />
        <Button icon="refresh" onClick={() => void detect()} disabled={checking || saving}>
          {t("onboarding.testConnection")}
        </Button>
        <Button variant="primary" onClick={finish} disabled={!canContinue}>
          {t("common.continue")}
        </Button>
      </div>
    </>
  );
}
