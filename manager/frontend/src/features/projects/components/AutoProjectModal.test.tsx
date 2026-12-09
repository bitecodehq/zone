import { afterAll, beforeAll, beforeEach, describe, expect, it, mock } from 'bun:test';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { chooseSelect } from '../../../test/select';
import type { ChatProviderOffer, WorkspaceChatProviders } from '../../chats/provider';

const mockGetWorkspaceChatProviders = mock(() => Promise.resolve({} as WorkspaceChatProviders));

mock.module('../../../api/chats', () => ({
  chatsApi: {
    getWorkspaceChatProviders: mockGetWorkspaceChatProviders,
  },
}));

let AutoProjectModal: typeof import('./AutoProjectModal').AutoProjectModal;

beforeAll(async () => {
  ({ AutoProjectModal } = await import('./AutoProjectModal'));
});

afterAll(() => {
  mock.restore();
});

const selfHosted: ChatProviderOffer = {
  provider: 'self_hosted',
  label: 'Self-hosted',
  usable: true,
  reason: null,
  models: [
    { name: 'qwen3:8b', label: 'qwen3:8b', efforts: ['auto', 'low', 'high'] },
    { name: 'devstral', label: 'devstral', efforts: ['auto'] },
  ],
  efforts: ['auto', 'low', 'high'],
  requires_model: false,
};

const anthropic: ChatProviderOffer = {
  provider: 'anthropic',
  label: 'Anthropic',
  usable: true,
  reason: null,
  models: [{ name: 'claude-opus-5', label: 'Opus 5', efforts: ['auto', 'high', 'max'] }],
  efforts: ['auto', 'high', 'max'],
  requires_model: false,
};

const openai: ChatProviderOffer = {
  provider: 'openai',
  label: 'OpenAI',
  usable: true,
  reason: null,
  models: [{ name: 'gpt-4o', label: 'GPT-4o', efforts: ['auto'] }],
  efforts: ['auto'],
  requires_model: true,
};

beforeEach(() => {
  mockGetWorkspaceChatProviders.mockReset();
  mockGetWorkspaceChatProviders.mockResolvedValue({
    default: selfHosted,
    providers: [selfHosted, anthropic, openai],
  } as WorkspaceChatProviders);
});

describe('AutoProjectModal', () => {
  it('renders nothing while closed', () => {
    render(
      <AutoProjectModal
        isOpen={false}
        onClose={() => {}}
        workspaceId={null}
        start={() => Promise.resolve({ chat_id: 'c' })}
        onStarted={() => {}}
      />
    );
    expect(screen.queryByTestId('auto-project-modal')).not.toBeInTheDocument();
  });

  it('refuses an empty brief without calling the server', async () => {
    const start = mock(() => Promise.resolve({ chat_id: 'c' }));
    render(
      <AutoProjectModal
        isOpen
        onClose={() => {}}
        workspaceId={null}
        start={start}
        onStarted={() => {}}
      />
    );

    const submit = screen.getByRole('button', { name: 'Start the interview' });
    expect(submit).toBeDisabled();
    fireEvent.change(screen.getByTestId('auto-project-brief'), { target: { value: '   ' } });
    expect(submit).toBeDisabled();
    expect(start).not.toHaveBeenCalled();
  });

  it('trims the brief, starts the interview and reports the chat', async () => {
    const start = mock(() => Promise.resolve({ chat_id: 'chat-42' }));
    const onStarted = mock(() => {});
    render(
      <AutoProjectModal
        isOpen
        onClose={() => {}}
        workspaceId={null}
        start={start}
        onStarted={onStarted}
      />
    );

    fireEvent.change(screen.getByTestId('auto-project-brief'), {
      target: { value: '  A habit tracker for the web  ' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Start the interview' }));

    await waitFor(() => {
      expect(onStarted).toHaveBeenCalledWith('chat-42');
    });
    expect(start).toHaveBeenCalledWith({ brief: 'A habit tracker for the web' });
  });

  it('shows the failure and keeps the brief', async () => {
    const start = mock(() => Promise.reject(new Error('No model is installed')));
    const onStarted = mock(() => {});
    render(
      <AutoProjectModal
        isOpen
        onClose={() => {}}
        workspaceId={null}
        start={start}
        onStarted={onStarted}
      />
    );

    fireEvent.change(screen.getByTestId('auto-project-brief'), {
      target: { value: 'A habit tracker' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Start the interview' }));

    await waitFor(() => {
      expect(screen.getByText('No model is installed')).toBeInTheDocument();
    });
    expect(onStarted).not.toHaveBeenCalled();
    expect(screen.getByTestId('auto-project-brief')).toHaveValue('A habit tracker');
  });

  it('closes from the cancel button', () => {
    const onClose = mock(() => {});
    render(
      <AutoProjectModal
        isOpen
        onClose={onClose}
        workspaceId={null}
        start={() => Promise.resolve({ chat_id: 'c' })}
        onStarted={() => {}}
      />
    );
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onClose).toHaveBeenCalled();
  });

  /// Without a workspace there are no providers to offer, and the brief alone
  /// still starts an interview the way it always did.
  it('asks nothing about providers when there is no workspace', async () => {
    render(
      <AutoProjectModal
        isOpen
        onClose={() => {}}
        workspaceId={null}
        start={() => Promise.resolve({ chat_id: 'c' })}
        onStarted={() => {}}
      />
    );

    expect(screen.queryByRole('combobox', { name: 'Interview provider' })).not.toBeInTheDocument();
    expect(mockGetWorkspaceChatProviders).not.toHaveBeenCalled();
  });

  it('sends the interview provider, model and effort and the task model it was given', async () => {
    const start = mock(() => Promise.resolve({ chat_id: 'chat-7' }));
    const onStarted = mock(() => {});
    render(
      <AutoProjectModal
        isOpen
        onClose={() => {}}
        workspaceId="ws-1"
        start={start}
        onStarted={onStarted}
      />
    );

    await waitFor(() => {
      expect(screen.getByRole('combobox', { name: 'Interview provider' })).toBeInTheDocument();
    });
    fireEvent.change(screen.getByTestId('auto-project-brief'), {
      target: { value: 'A habit tracker' },
    });
    chooseSelect('Interview provider', 'Anthropic');
    chooseSelect('Interview model', 'Opus 5');
    chooseSelect('Interview effort', 'Max');
    // The task model comes off the workspace's own provider, which a task run
    // uses whichever provider the interview was moved to.
    chooseSelect('Task model', 'devstral');
    fireEvent.click(screen.getByRole('button', { name: 'Start the interview' }));

    await waitFor(() => {
      expect(onStarted).toHaveBeenCalledWith('chat-7');
    });
    expect(start).toHaveBeenCalledWith({
      brief: 'A habit tracker',
      provider: 'anthropic',
      provider_model: 'claude-opus-5',
      reasoning_effort: 'max',
      task_model: 'devstral',
    });
  });

  it('names a model for a provider that must be given one', async () => {
    const start = mock(() => Promise.resolve({ chat_id: 'chat-9' }));
    const onStarted = mock(() => {});
    render(
      <AutoProjectModal
        isOpen
        onClose={() => {}}
        workspaceId="ws-1"
        start={start}
        onStarted={onStarted}
      />
    );

    await waitFor(() => {
      expect(screen.getByRole('combobox', { name: 'Interview provider' })).toBeInTheDocument();
    });
    fireEvent.change(screen.getByTestId('auto-project-brief'), {
      target: { value: 'A habit tracker' },
    });
    chooseSelect('Interview provider', 'OpenAI');
    fireEvent.click(screen.getByRole('button', { name: 'Start the interview' }));

    await waitFor(() => {
      expect(onStarted).toHaveBeenCalledWith('chat-9');
    });
    expect(start).toHaveBeenCalledWith({
      brief: 'A habit tracker',
      provider: 'openai',
      provider_model: 'gpt-4o',
    });
  });

  /// Leaving every choice alone sends none of them, so the workspace decides
  /// exactly as it did before the choices existed.
  it('sends only the brief when nothing is chosen', async () => {
    const start = mock(() => Promise.resolve({ chat_id: 'chat-8' }));
    const onStarted = mock(() => {});
    render(
      <AutoProjectModal
        isOpen
        onClose={() => {}}
        workspaceId="ws-1"
        start={start}
        onStarted={onStarted}
      />
    );

    await waitFor(() => {
      expect(screen.getByRole('combobox', { name: 'Interview provider' })).toBeInTheDocument();
    });
    fireEvent.change(screen.getByTestId('auto-project-brief'), {
      target: { value: 'A habit tracker' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Start the interview' }));

    await waitFor(() => {
      expect(onStarted).toHaveBeenCalledWith('chat-8');
    });
    expect(start).toHaveBeenCalledWith({ brief: 'A habit tracker' });
  });
});
