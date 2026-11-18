SET LOCAL lock_timeout = '5s';

-- The model an auto project's task runs use, chosen when the interview was
-- opened. The planner chat carries it until `finalize_project` reads it, and
-- the project keeps it so tasks the driver adds later run on the same model.
ALTER TABLE chats
    ADD COLUMN auto_task_model text,
    ADD CONSTRAINT chats_auto_task_model_check CHECK (
        auto_task_model IS NULL OR btrim(auto_task_model) <> ''
    );

ALTER TABLE projects
    ADD COLUMN task_model text,
    ADD CONSTRAINT projects_task_model_check CHECK (
        task_model IS NULL OR btrim(task_model) <> ''
    );
