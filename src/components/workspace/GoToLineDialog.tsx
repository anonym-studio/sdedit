import { useEffect, useRef, useState } from 'react';
import { useDisplayLanguage } from '../../services/displayLanguage';
import { parseGoToLineInput } from '../../services/editorMeta';

export function GoToLineDialog({
  maxLines,
  initialLine,
  onJump,
  onClose,
}: {
  maxLines: number;
  initialLine: number;
  onJump(line: number, column: number): void;
  onClose(): void;
}) {
  const labels = useDisplayLanguage();
  const dialog = useRef<HTMLDialogElement>(null);
  const [value, setValue] = useState(String(initialLine));
  const [error, setError] = useState<string>();

  useEffect(() => { dialog.current?.showModal(); }, []);

  return (
    <dialog
      className="workspace-dialog"
      ref={dialog}
      aria-label={labels['go-to-line']}
      onCancel={event => { event.preventDefault(); onClose(); }}
    >
      <form
        onSubmit={event => {
          event.preventDefault();
          const parsed = parseGoToLineInput(value, maxLines);
          if (!parsed) {
            setError(labels.goToLineInvalid);
            return;
          }
          onClose();
          onJump(parsed.line, parsed.column);
        }}
      >
        <label>
          {labels.goToLinePrompt}
          <input
            autoFocus
            value={value}
            placeholder="42 or 42:10"
            onChange={event => {
              setValue(event.target.value);
              setError(undefined);
            }}
          />
        </label>
        {error && <p role="alert">{error}</p>}
        <div className="dialog-actions">
          <button type="button" onClick={onClose}>{labels.cancel}</button>
          <button className="button-primary" type="submit">{labels.go}</button>
        </div>
      </form>
    </dialog>
  );
}
