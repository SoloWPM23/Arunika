// Viewer Quiz di panel tengah: soal pilihan ganda, penjelasan bersitasi, skor sementara, dan ringkasan percobaan.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { tauriApi, type chatCitation, type quizAttempt, type quizItem, type studioDetail } from "../../lib/tauriApi";
import { CitedInline } from "../chat/answerText";
import { StudioOutputMenu } from "./studioOutputMenu";
import viewStyles from "./studioView.module.css";
import styles from "./practiceView.module.css";

// Huruf opsi jawaban.
const letters = ["A", "B", "C", "D"];

type quizViewProps = {
  outputId: string;
  onClose: () => void;
  onOpenCitation: (citation: chatCitation) => void;
  onCustomize: () => void;
  onExplain: (question: string) => void;
};

// Indeks soal pertama yang belum dijawab dalam percobaan.
const firstUnanswered = (attempt: quizAttempt, total: number) =>
  Array.from({ length: total }, (_, index) => index).find((index) => !attempt.answers.some((answer) => answer.questionIndex === index)) ?? 0;

// Viewer satu Quiz beserta percobaannya.
export function QuizView({ outputId, onClose, onOpenCitation, onCustomize, onExplain }: quizViewProps) {
  const { t, i18n } = useTranslation();
  const [detail, setDetail] = useState<studioDetail | null>(null);
  const [attempts, setAttempts] = useState<quizAttempt[]>([]);
  const [viewing, setViewing] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const questions = ((detail?.contentJson as { questions?: quizItem[] } | undefined)?.questions ?? []) as quizItem[];

  useEffect(() => {
    // Memuat soal dan percobaan, lalu melanjutkan percobaan yang belum selesai atau memulai yang pertama.
    const load = async () => {
      const loaded = await tauriApi.getStudioOutput(outputId);
      const total = ((loaded.contentJson as { questions?: quizItem[] }).questions ?? []).length;
      let saved = await tauriApi.getQuizAttempts(outputId);
      if (saved.length === 0) saved = await tauriApi.startQuizAttempt(outputId);
      setDetail(loaded);
      setAttempts(saved);
      setViewing(saved[0].completedAt === null ? firstUnanswered(saved[0], total) : null);
    };
    load().catch((reason) => setError(String(reason)));
  }, [outputId]);

  const attempt = attempts[0];
  const question = viewing === null ? undefined : questions[viewing];
  const answer = attempt?.answers.find((item) => item.questionIndex === viewing);

  // Menyimpan pilihan jawaban untuk soal yang sedang dibuka.
  const choose = async (selectedIndex: number) => {
    if (!attempt || viewing === null || answer) return;
    try {
      setAttempts(await tauriApi.answerQuizQuestion(outputId, attempt.id, viewing, selectedIndex));
    } catch (reason) {
      setError(String(reason));
    }
  };

  // Memulai percobaan baru dari soal pertama.
  const retake = async () => {
    try {
      setAttempts(await tauriApi.startQuizAttempt(outputId));
      setViewing(0);
    } catch (reason) {
      setError(String(reason));
    }
  };

  const difficulty = detail?.options.difficulty ?? "medium";
  const finished = attempt?.completedAt != null;
  const earlier = attempts.slice(1).filter((item) => item.completedAt !== null);
  const dateFormat = new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium", timeStyle: "short" });

  return (
    <>
      <div className={viewStyles.header}>
        <IconButton icon="chevronLeft" label={t("studio.backToChat")} onClick={onClose} />
        <div className={styles.headerText}>
          <h2 className={styles.headerTitle}>{t("studio.quiz")}</h2>
          {detail && attempt && (
            <span className={styles.headerMeta}>
              {t("quiz.meta", {
                count: questions.length,
                difficulty: t(`studio.difficultyLabel.${difficulty}`),
                score: attempt.score,
                answered: attempt.answers.length,
              })}
            </span>
          )}
        </div>
        <Button icon="edit" disabled={!detail} onClick={onCustomize}>
          {t("studio.customizeAction")}
        </Button>
        <StudioOutputMenu
          outputId={outputId}
          kind="quiz"
          title={detail?.title ?? null}
          onRenamed={(title) => setDetail((value) => value && { ...value, title })}
          onDeleted={onClose}
          onError={setError}
        />
      </div>

      <div key={viewing ?? "summary"} className={styles.body}>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
        {detail && attempt && question && viewing !== null && (
          <div className={styles.column}>
            <div className={styles.progress}>
              <span className={styles.progressLabel}>{t("quiz.questionOf", { current: viewing + 1, total: questions.length })}</span>
              <span className={styles.bar} role="progressbar" aria-valuemin={1} aria-valuemax={questions.length} aria-valuenow={viewing + 1}>
                <span className={styles.barValue} style={{ width: `${((viewing + 1) / questions.length) * 100}%` }} />
              </span>
            </div>
            <h1 className={styles.prompt}>{question.prompt}</h1>
            <ol className={styles.options}>
              {question.options.map((option, index) => {
                const isCorrect = index === question.correctIndex;
                const chosen = answer?.selectedIndex === index;
                const className = answer && isCorrect ? styles.optionCorrect : chosen ? styles.optionWrong : styles.option;
                return (
                  <li key={index}>
                    <button type="button" className={className} disabled={answer !== undefined} onClick={() => void choose(index)}>
                      <span className={styles.letter}>{letters[index]}</span>
                      <span className={styles.optionText}>{option}</span>
                      {answer && isCorrect && (
                        <span className={styles.verdictCorrect}>
                          <Icon name="check" size={16} />
                          {t("quiz.correct")}
                        </span>
                      )}
                      {chosen && !isCorrect && (
                        <span className={styles.verdictWrong}>
                          <Icon name="x" size={16} />
                          {t("quiz.incorrect")}
                        </span>
                      )}
                    </button>
                  </li>
                );
              })}
            </ol>
            {answer && (
              <div className={styles.why}>
                <span className={styles.whyLabel}>{t("quiz.why")}</span>
                <p className={styles.whyText}>
                  <CitedInline
                    segments={[{ kind: "text", text: question.explanation }, ...question.citations.map((number) => ({ kind: "citation" as const, number }))]}
                    citations={detail.citations}
                    onOpenCitation={onOpenCitation}
                  />
                </p>
              </div>
            )}
            <div className={styles.footer}>
              <Button
                variant="ghost"
                icon="chat"
                onClick={() =>
                  onExplain(
                    t("quiz.explainPrompt", {
                      question: question.prompt,
                      answer: question.options[question.correctIndex],
                      explanation: question.explanation,
                    }),
                  )
                }
              >
                {t("quiz.explain")}
              </Button>
              {answer &&
                (finished ? (
                  <Button variant="primary" onClick={() => setViewing(null)}>
                    {t("quiz.seeResults")}
                  </Button>
                ) : (
                  <Button variant="primary" onClick={() => setViewing(firstUnanswered(attempt, questions.length))}>
                    {t("quiz.next")}
                  </Button>
                ))}
            </div>
          </div>
        )}
        {detail && attempt && finished && viewing === null && (
          <div className={styles.column}>
            <p className={styles.sectionLabel}>{t("quiz.resultTitle")}</p>
            <p className={styles.score}>{t("quiz.result", { score: attempt.score, total: questions.length })}</p>
            {attempt.score === questions.length ? (
              <p className={styles.missedLine}>{t("quiz.allCorrect")}</p>
            ) : (
              <>
                <p className={styles.sectionLabel}>{t("quiz.missed")}</p>
                <ul className={styles.missed}>
                  {attempt.answers
                    .filter((item) => !item.isCorrect)
                    .map((item) => {
                      const missed = questions[item.questionIndex];
                      return (
                        <li key={item.questionIndex} className={styles.missedItem}>
                          <span className={styles.missedPrompt}>{missed.prompt}</span>
                          <span className={styles.missedLine}>{t("quiz.yourAnswer", { answer: missed.options[item.selectedIndex] })}</span>
                          <span className={styles.missedLine}>{t("quiz.correctAnswer", { answer: missed.options[missed.correctIndex] })}</span>
                        </li>
                      );
                    })}
                </ul>
              </>
            )}
            {earlier.length > 0 && (
              <>
                <p className={styles.sectionLabel}>{t("quiz.history")}</p>
                <ul className={styles.history}>
                  {earlier.map((item) => (
                    <li key={item.id}>
                      {t("quiz.attempt", {
                        date: dateFormat.format(item.startedAt),
                        score: item.score,
                        total: questions.length,
                      })}
                    </li>
                  ))}
                </ul>
              </>
            )}
            <div className={styles.footer}>
              <span />
              <Button variant="primary" icon="refresh" onClick={() => void retake()}>
                {t("quiz.retake")}
              </Button>
            </div>
          </div>
        )}
      </div>
    </>
  );
}
