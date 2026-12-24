import { useState } from "react";
import { create } from "zustand";
import { useText } from "../state/studio.ts";
import { Dialog } from "./menu.tsx";

interface Question {
  title: string;
  hint?: string;
  /** With this, people write something. */
  start?: string;
  action: string;
  bad?: boolean;
  answer: (text: string | null) => void;
}

const useQuestion = create<{ question: Question | null }>(() => ({ question: null }));

function put(question: Omit<Question, "answer">): Promise<string | null> {
  return new Promise((resolve) => {
    const answer = (text: string | null) => {
      useQuestion.setState({ question: null });
      resolve(text);
    };
    useQuestion.setState({ question: { ...question, answer } });
  });
}

/** Asks for a few words. Nothing if people changed their mind. */
export function askText(title: string, start: string, action: string): Promise<string | null> {
  return put({ title, start, action });
}

/** Asks before something is gone. */
export async function askSure(title: string, hint: string, action: string): Promise<boolean> {
  return (await put({ title, hint, action, bad: true })) !== null;
}

function Form({ question }: { question: Question }) {
  const [value, setValue] = useState(question.start ?? "");
  const text = useText();
  const { answer, start, bad } = question;
  return (
    <Dialog title={question.title} onClose={() => answer(null)}>
      <form
        style={{ display: "contents" }}
        onSubmit={(event) => {
          event.preventDefault();
          answer(value.trim());
        }}
      >
        {question.hint && <p className="quiet">{question.hint}</p>}
        {start !== undefined && (
          <input
            className="input"
            value={value}
            aria-label={question.title}
            onFocus={(event) => event.target.select()}
            onChange={(event) => setValue(event.target.value)}
          />
        )}
        <div className="row end">
          <button type="button" className="button" onClick={() => answer(null)}>
            {text.common.cancel}
          </button>
          <button
            type="submit"
            className={bad ? "button bad" : "button main"}
            disabled={start !== undefined && !value.trim()}
          >
            {question.action}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

export function QuestionLayer() {
  const { question } = useQuestion();
  return question && <Form key={question.title} question={question} />;
}
