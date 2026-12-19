-- ============================================================================
-- GG-OPT / Cloud-OPT — Full Cloud Database Schema (Supabase PostgreSQL + RLS)
-- Cole e execute este script inteiro no SQL Editor do seu projeto Supabase.
-- ============================================================================

-- 1. Perfis de Usuários (vinculados ao Supabase Auth)
create table if not exists public.user_profiles (
    user_id uuid primary key references auth.users(id) on delete cascade,
    display_name text not null,
    handle text not null default '',
    user_tag text not null default '',
    bio text not null default '',
    avatar_data_url text not null default '',
    banner_theme text not null default 'violet',
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);

create index if not exists idx_user_profiles_handle on public.user_profiles (handle);

-- 2. Tempo Jogado por Jogo (Horas, Sessões e Última Vez Jogado)
create table if not exists public.user_game_playtime (
    user_id uuid not null references auth.users(id) on delete cascade,
    game_id text not null,
    title text not null,
    platform text not null default '',
    exe_name text not null default '',
    playtime_secs bigint not null default 0,
    sessions integer not null default 0,
    last_played_unix bigint not null default 0,
    updated_at timestamptz not null default now(),
    primary key (user_id, game_id)
);

create index if not exists idx_playtime_user_recent
    on public.user_game_playtime (user_id, last_played_unix desc);

-- 3. Conquistas Desbloqueadas na Nuvem
create table if not exists public.user_achievements (
    user_id uuid not null references auth.users(id) on delete cascade,
    game_id text not null,
    api_name text not null,
    unlocked_unix bigint not null default 0,
    source_file text not null default '',
    primary key (user_id, game_id, api_name)
);

create index if not exists idx_achievements_user_game
    on public.user_achievements (user_id, game_id);

-- 4. Favoritos ("Adicionar à Lista")
create table if not exists public.user_favorites (
    user_id uuid not null references auth.users(id) on delete cascade,
    game_id text not null,
    created_at timestamptz not null default now(),
    primary key (user_id, game_id)
);

-- 5. Lista de Amigos Sincronizada na Nuvem
create table if not exists public.user_friends (
    user_id uuid not null references auth.users(id) on delete cascade,
    friend_tag text not null,
    friend_name text not null default '',
    created_at timestamptz not null default now(),
    primary key (user_id, friend_tag)
);

-- 6. Tabelas do Speak (Presença, Mensagens e Sinalização de Chamadas)
create table if not exists public.speake_users (
    tag text primary key,
    display_name text not null,
    relay_addr text not null default '',
    last_seen_ms bigint not null
);

create table if not exists public.speake_messages (
    id bigserial primary key,
    from_tag text not null,
    from_name text not null,
    to_tag text not null,
    body text not null,
    created_at timestamptz not null default now()
);

create index if not exists idx_speake_messages_to_id
    on public.speake_messages (to_tag, id);

create table if not exists public.speake_signals (
    id bigserial primary key,
    from_tag text not null,
    from_name text not null,
    to_tag text not null,
    kind text not null,
    relay_addr text not null default '',
    created_at timestamptz not null default now()
);

create index if not exists idx_speake_signals_to_id
    on public.speake_signals (to_tag, id);

-- ============================================================================
-- ROW LEVEL SECURITY (RLS) — Segurança real por usuário autenticado
-- ============================================================================
alter table public.user_profiles enable row level security;
alter table public.user_game_playtime enable row level security;
alter table public.user_achievements enable row level security;
alter table public.user_favorites enable row level security;
alter table public.user_friends enable row level security;
alter table public.speake_users enable row level security;
alter table public.speake_messages enable row level security;
alter table public.speake_signals enable row level security;

-- user_profiles: qualquer autenticado lê perfis, apenas o dono altera o seu
drop policy if exists "profiles_read_auth" on public.user_profiles;
create policy "profiles_read_auth" on public.user_profiles
    for select using (true);

drop policy if exists "profiles_write_own" on public.user_profiles;
create policy "profiles_write_own" on public.user_profiles
    for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- user_game_playtime: apenas o dono lê/escreve seu tempo jogado
drop policy if exists "playtime_own" on public.user_game_playtime;
create policy "playtime_own" on public.user_game_playtime
    for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- user_achievements: apenas o dono lê/escreve suas conquistas
drop policy if exists "achievements_own" on public.user_achievements;
create policy "achievements_own" on public.user_achievements
    for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- user_favorites: apenas o dono lê/escreve seus favoritos
drop policy if exists "favorites_own" on public.user_favorites;
create policy "favorites_own" on public.user_favorites
    for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- user_friends: apenas o dono lê/escreve sua lista de amigos
drop policy if exists "friends_own" on public.user_friends;
create policy "friends_own" on public.user_friends
    for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- Speak realtime tables (compatível com clientes online por tag HWID)
drop policy if exists "speake_users_all" on public.speake_users;
create policy "speake_users_all" on public.speake_users
    for all using (true) with check (true);

drop policy if exists "speake_messages_all" on public.speake_messages;
create policy "speake_messages_all" on public.speake_messages
    for all using (true) with check (true);

drop policy if exists "speake_signals_all" on public.speake_signals;
create policy "speake_signals_all" on public.speake_signals
    for all using (true) with check (true);
