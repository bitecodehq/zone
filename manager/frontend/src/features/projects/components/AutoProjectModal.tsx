import { Button, Modal, Select } from '@zone/ui';
import { type FormEvent, useId, useMemo, useState } from 'react';
import { getErrors } from '../../../validation';
import { useWorkspaceChatProviders } from '../../chats/hooks';
import type { ChatProviderOffer, ReasoningEffort } from '../../chats/provider';
import {
  AUTO_EFFORT,
  AUTO_MODEL,
  asksModelName,
  DEFAULT_PROVIDER,
  effortsFor,
  keepEffort,
  MODEL_NAME_PLACEHOLDER,
  modelSelectOptions,
  providerChoices,
  reasoningOptions,
} from '../../chats/utils';
import { AutoProjectRequestSchema } from '../schemas';
import type { AutoProjectRequest, AutoProjectResponse } from '../types';

interface AutoProjectModalProps {
  isOpen: boolean;
  onClose: () => void;
  /** Whose providers the interview may run on. Null hides the choice. */
  workspaceId: string | null;
  /** Opens the interview; resolves with the planner chat to go to. */
  start: (request: AutoProjectRequest) => Promise<AutoProjectResponse>;
  onStarted: (chatId: string) => void;
}

const PLACEHOLDER =
  'A recipe app for iOS and Android with a shared backend. Users save recipes, plan a week ' +
  'of meals and get a shopping list. Calm, warm look; subtle animations.';

/**
 * The one field an auto project starts from. Everything else -- platforms,
 * stack, repository, design, tests, CI, deployment -- is asked in the chat
 * this opens, so the modal asks for nothing it would only have to ask again.
 *
 * What it does ask beyond the brief is who answers: the provider, model and
 * effort the interview runs on, and separately the model the project's task
 * runs use. Interviewing and implementing are different jobs and are worth
 * different models, so neither choice is derived from the other. Every one of
 * them may be left alone, and then the workspace's own settings decide.
 */
export function AutoProjectModal({
  isOpen,
  onClose,
  workspaceId,
  start,
  onStarted,
}: AutoProjectModalProps) {
  const briefId = useId();
  const taskModelId = useId();
  const [brief, setBrief] = useState('');
  const [provider, setProvider] = useState<string>(DEFAULT_PROVIDER);
  const [model, setModel] = useState<string>(AUTO_MODEL);
  const [effort, setEffort] = useState<ReasoningEffort>(AUTO_EFFORT);
  const [taskModel, setTaskModel] = useState<string>(AUTO_MODEL);
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const { providers } = useWorkspaceChatProviders(isOpen ? (workspaceId ?? null) : null);

  // The offer the interview runs on: the one chosen, else the workspace's.
  const offer: ChatProviderOffer | null = useMemo(() => {
    if (!providers) return null;
    if (provider === DEFAULT_PROVIDER) return providers.default;
    return providers.providers.find((candidate) => candidate.provider === provider) ?? null;
  }, [providers, provider]);

  const efforts = offer ? effortsFor(offer, model) : [];

  // A task run takes the workspace's own route rather than the interview's,
  // so the models it may be put on are the workspace default's, whichever
  // provider the interview was moved to.
  const taskOffer = providers?.default ?? null;

  const chooseProvider = (value: string) => {
    setProvider(value);
    const next =
      value === DEFAULT_PROVIDER
        ? providers?.default
        : providers?.providers.find((candidate) => candidate.provider === value);
    const first = next?.requires_model ? next.models[0]?.name : undefined;
    setModel(first ?? AUTO_MODEL);
    setEffort(keepEffort(effort, next ? effortsFor(next, first ?? null) : []));
  };

  const chooseModel = (value: string) => {
    setModel(value);
    if (offer) setEffort(keepEffort(effort, effortsFor(offer, value)));
  };

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    const named = model.trim();
    const request: AutoProjectRequest = {
      brief: brief.trim(),
      ...(provider === DEFAULT_PROVIDER
        ? {}
        : { provider, ...(named && named !== AUTO_MODEL ? { provider_model: named } : {}) }),
      ...(effort === AUTO_EFFORT ? {} : { reasoning_effort: effort }),
      ...(taskModel.trim() && taskModel !== AUTO_MODEL ? { task_model: taskModel.trim() } : {}),
    };
    const errors = getErrors(AutoProjectRequestSchema, request);
    if (Object.keys(errors).length > 0) {
      setError(errors.brief ?? 'Describe the project first');
      return;
    }
    setError(null);
    setSubmitting(true);
    try {
      const started = await start(request);
      setBrief('');
      onStarted(started.chat_id);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not start the project');
    } finally {
      setSubmitting(false);
    }
  };

  // Dismissal while start() is pending would let its completion navigate a
  // page the person had already closed; the dialog stays until it settles.
  const close = () => {
    if (!submitting) onClose();
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={close}
      title="Auto project"
      size="lg"
      data-testid="auto-project-modal"
    >
      <p className="auto-project-intro">
        Describe what you want built. Zone interviews you in a chat until every task can be written
        without guessing, then creates the project and its tasks and runs them: each change is
        checked, reviewed by a second model, fixed, merged and reported.
      </p>
      <form className="ui-form" onSubmit={handleSubmit}>
        <div className="form-group">
          <label htmlFor={briefId}>Brief</label>
          <textarea
            id={briefId}
            value={brief}
            onChange={(e) => setBrief(e.target.value)}
            placeholder={PLACEHOLDER}
            rows={6}
            className={error ? 'input-error' : ''}
            data-testid="auto-project-brief"
          />
          {error && (
            <span className="field-error" role="alert">
              {error}
            </span>
          )}
        </div>
        {providers && (
          <>
            <div className="form-row">
              <Select
                label="Interview provider"
                aria-label="Interview provider"
                helpText="Who asks the questions. Default follows the workspace."
                value={provider}
                options={providerChoices(providers.default, providers.providers)}
                onValueChange={chooseProvider}
                disabled={submitting}
              />
              {offer && asksModelName(offer) ? (
                <div className="form-group">
                  <label htmlFor={`${briefId}-model`}>Interview model</label>
                  <input
                    id={`${briefId}-model`}
                    type="text"
                    value={model === AUTO_MODEL ? '' : model}
                    placeholder={MODEL_NAME_PLACEHOLDER}
                    onChange={(e) => chooseModel(e.target.value)}
                    disabled={submitting}
                    data-testid="auto-project-model-name"
                  />
                </div>
              ) : (
                offer && (
                  <Select
                    label="Interview model"
                    aria-label="Interview model"
                    helpText="Automatic lets the provider pick."
                    value={model}
                    options={modelSelectOptions(offer, model)}
                    onValueChange={chooseModel}
                    disabled={submitting}
                  />
                )
              )}
            </div>
            <div className="form-row">
              {efforts.length > 0 && (
                <Select
                  label="Interview effort"
                  aria-label="Interview effort"
                  helpText="How hard the interview reasons about your answers."
                  value={effort}
                  options={reasoningOptions(efforts)}
                  onValueChange={(value) => setEffort(value as ReasoningEffort)}
                  disabled={submitting}
                />
              )}
              {taskOffer &&
                (asksModelName(taskOffer) ? (
                  <div className="form-group">
                    <label htmlFor={taskModelId}>Task model</label>
                    <input
                      id={taskModelId}
                      type="text"
                      value={taskModel === AUTO_MODEL ? '' : taskModel}
                      placeholder={MODEL_NAME_PLACEHOLDER}
                      onChange={(e) => setTaskModel(e.target.value)}
                      disabled={submitting}
                      data-testid="auto-project-task-model-name"
                    />
                  </div>
                ) : (
                  <Select
                    label="Task model"
                    aria-label="Task model"
                    helpText="What writes the code, on the workspace's own provider."
                    value={taskModel}
                    options={modelSelectOptions(taskOffer, taskModel)}
                    onValueChange={setTaskModel}
                    disabled={submitting}
                  />
                ))}
            </div>
          </>
        )}
        <div className="modal-actions">
          <Button type="button" variant="secondary" onClick={close} disabled={submitting}>
            Cancel
          </Button>
          <Button type="submit" disabled={submitting || !brief.trim()}>
            {submitting ? 'Opening the interview…' : 'Start the interview'}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
