import type { AppLanguage } from './types';

export interface Translations {
  appName: string;
  home: string;
  explore: string;
  search: string;
  library: string;
  settings: string;
  account: string;
  searchPlaceholder: string;
  searchHint: string;
  retry: string;
  back: string;
  loadMore: string;
  noTracksPlaying: string;
  selectTrackHint: string;
  queue: string;
  queueSourceLabel: string;
  startRadio: string;
  sleepTimer: string;
  sleepOff: string;
  sleepAfterTrack: string;
  sleepMinutesUnit: string;
  equalizer: string;
  eqEnabled: string;
  eqBassBoost: string;
  eqReverb: string;
  eqSpatial: string;
  eqSpeed: string;
  eqSavePreset: string;
  eqPresetName: string;
  lyrics: string;
  noLyrics: string;
  instrumental: string;
  syncedLyrics: string;
  plainLyrics: string;
  playAll: string;
  shuffle: string;
  repeat: string;
  playNext: string;
  addToQueue: string;
  like: string;
  unlike: string;
  addToPlaylist: string;
  removeFromPlaylist: string;
  deletePlaylist: string;
  createPlaylist: string;
  newPlaylistName: string;
  create: string;
  cancel: string;
  likedSongs: string;
  recentHistory: string;
  localPlaylists: string;
  downloadsTitle: string;
  downloadsEmpty: string;
  videoClip: string;
  artworkMode: string;
  backgroundClipMode: string;
  fullscreen: string;
  exitFullscreen: string;
  videoUnavailable: string;
  videoLoading: string;
  greetingHello: string;
  greetingGuest: string;
  farewellText: string;
  farewellSub: string;
  resumeLocalTitle: string;
  resumeDeviceTitle: string;
  resumeAction: string;
  resumeFromPos: string;
  stats: {
    title: string;
    subtitle: string;
    today: string;
    week: string;
    month: string;
    allTime: string;
    totalPlays: string;
    favoriteTrack: string;
    topTracks: string;
    topArtists: string;
    accountHistory: string;
    playsUnit: string;
    empty: string;
    sourceNote: string;
  };
  downloadTrack: string;
  downloadedTrack: string;
  downloadingTrack: string;
  deleteDownload: string;
  lyricsOffsetLabel: string;
  lyricsSyncTitle: string;
  lyricsSyncEarlier: string;
  lyricsSyncLater: string;
  lyricsSyncReset: string;
  refreshLyrics: string;
  transcribeAi: string;
  retranscribeAi: string;
  alignPlainAi: string;
  transcribingAi: string;
  lyricsSourceTitle: string;
  lyricsSourceAuto: string;
  lyricsSourceCached: string;
  lyricsSourceSyncedTag: string;
  lyricsSourcesEnabled: string;
  whisperAutoFallbackLabel: string;
  whisperUseVadLabel: string;
  whisperVocalSepLabel: string;
  whisperSmartModelLabel: string;
  whisperTitle: string;
  whisperDesc: string;
  whisperModelLabel: string;
  whisperLangLabel: string;
  whisperDownload: string;
  whisperDownloading: string;
  whisperDelete: string;
  whisperInstalled: string;
  badgeRecommended: string;
  badgeBestQuality: string;
  badgeHighAccuracy: string;
  badgeLight: string;
  badgeBestRu: string;
  badgeBestJp: string;
  badgeBestMusic: string;
  miniPlayer: string;
  miniOpenMain: string;
  syncTitle: string;
  syncDesc: string;
  syncThisDevice: string;
  syncNoPeers: string;
  syncManualPlaceholder: string;
  syncConnectBtn: string;
  syncSendHandoff: string;
  syncPullHandoff: string;
  syncPushBundle: string;
  syncPullBundle: string;
  syncHandoffSent: string;
  syncHandoffPulled: string;
  syncHandoffEmpty: string;
  syncBundleDone: string;
  handoffTitle: string;
  syncQrTitle: string;
  syncQrDesc: string;
  syncRefreshCode: string;
  syncCodePlaceholder: string;
  syncCodeBtn: string;
  syncShareAccount: string;
  syncAccountShared: string;
  syncPairedSuccess: string;
  noClipHint: string;
  albumLabel: string;
  quickLiked: string;
  quickHistory: string;
  quickDownloads: string;
  quickPlaylists: string;
  ytmPlaylists: string;
  tracksCount: string;
  recentSearches: string;
  clearHistory: string;
  filters: {
    ALL: string;
    SONGS: string;
    VIDEOS: string;
    ALBUMS: string;
    ARTISTS: string;
    PLAYLISTS: string;
  };
  auth: {
    title: string;
    guest: string;
    connected: string;
    signInWeb: string;
    waitingWeb: string;
    importExport: string;
    tokenPlaceholder: string;
    importBtn: string;
    exportBtn: string;
    copiedToken: string;
    logout: string;
  };
  closePrompt: {
    title: string;
    body: string;
    rememberNote: string;
    minimizeTray: string;
    exitApp: string;
  };
  cachePrompt: {
    title: string;
    body: string;
    audioLabel: string;
    audioOff: string;
    audioLiked: string;
    audioAll: string;
    lyricsLabel: string;
    clipsLabel: string;
    limitLabel: string;
    note: string;
    save: string;
    disableAll: string;
  };
  settingsSections: {
    general: string;
    appearance: string;
    audio: string;
    network: string;
    storage: string;
  };
  prefs: {
    interfaceLang: string;
    contentLang: string;
    contentCountry: string;
    themeMode: string;
    themeSystem: string;
    themeLight: string;
    themeDark: string;
    themeAmoled: string;
    paletteSource: string;
    paletteDynamic: string;
    paletteDefault: string;
    paletteCustom: string;
    customColor: string;
    surfaceStyle: string;
    surfaceMd3: string;
    surfaceGlass: string;
    appIcon: string;
    iconAuto: string;
    iconAurora: string;
    iconVinyl: string;
    iconExpressive: string;
    iconFrost: string;
    windowMica: string;
    winterTheme: string;
    customCursor: string;
    customCursorDesc: string;
    launchAnimation: string;
    closeBehavior: string;
    closeAsk: string;
    closeExit: string;
    closeTray: string;
    smtcIntegration: string;
    audioQuality: string;
    qualityAuto: string;
    qualityHigh: string;
    qualityMedium: string;
    qualityLow: string;
    normalization: string;
    crossfadeDuration: string;
    crossfadeOff: string;
    gaplessPlayback: string;
    autoplayRadio: string;
    outputDevice: string;
    defaultDevice: string;
    proxyMode: string;
    proxySystem: string;
    proxyDirect: string;
    proxyHttp: string;
    proxySocks5: string;
    proxyHost: string;
    proxyPort: string;
    proxyUser: string;
    proxyPass: string;
    testConnection: string;
    applyProxy: string;
    cacheUsed: string;
    cacheLimitMb: string;
    cacheAudioMode: string;
    cacheAudioOff: string;
    cacheAudioLiked: string;
    cacheAudioAll: string;
    cacheLyrics: string;
    prefetchClips: string;
    clearCache: string;
    clearLyricsCache: string;
    openCacheFolder: string;
    cacheOff: string;
    cacheCleared: string;
    downloadFolder: string;
    downloadFormat: string;
    formatMp3: string;
    formatOriginal: string;
    downloadSubfolders: string;
    downloadEmbedCover: string;
    chooseFolder: string;
    openFolder: string;
  };
  clearQueue: string;
  moveUp: string;
  moveDown: string;
  quickPicks: string;
  shuffleLiked: string;
  openStats: string;
}

const ru: Translations = {
  appName: 'FlopyTubeM',
  home: 'Главная',
  explore: 'Навигатор',
  search: 'Поиск',
  library: 'Библиотека',
  settings: 'Настройки',
  account: 'Аккаунт',
  searchPlaceholder: 'Треки, альбомы, исполнители...',
  searchHint: 'Ctrl+K',
  retry: 'Повторить',
  back: 'Назад',
  loadMore: 'Загрузить ещё',
  noTracksPlaying: 'Ничего не играет',
  selectTrackHint: 'Выберите трек на главной или в поиске',
  queue: 'Очередь',
  queueSourceLabel: 'Источник',
  startRadio: 'Запустить микс',
  sleepTimer: 'Таймер сна',
  sleepOff: 'Выкл.',
  sleepAfterTrack: 'После трека',
  sleepMinutesUnit: 'мин',
  equalizer: 'Эквалайзер и эффекты',
  eqEnabled: 'Включить эквалайзер',
  eqBassBoost: 'Усиление басов',
  eqReverb: 'Реверберация',
  eqSpatial: 'Пространство (Spatial)',
  eqSpeed: 'Скорость воспроизведения',
  eqSavePreset: 'Сохранить',
  eqPresetName: 'Название пресета',
  lyrics: 'Текст',
  noLyrics: 'Текст песни не найден',
  instrumental: 'Инструментальный трек',
  syncedLyrics: 'Синхронизированный текст',
  plainLyrics: 'Обычный текст',
  playAll: 'Воспроизвести',
  shuffle: 'Перемешать',
  repeat: 'Повтор',
  playNext: 'Включить следующим',
  addToQueue: 'Добавить в очередь',
  like: 'Нравится',
  unlike: 'Убрать лайк',
  addToPlaylist: 'В плейлист',
  removeFromPlaylist: 'Убрать из плейлиста',
  deletePlaylist: 'Удалить плейлист',
  createPlaylist: 'Новый плейлист',
  newPlaylistName: 'Название плейлиста',
  create: 'Создать',
  cancel: 'Отмена',
  likedSongs: 'Мне нравится',
  recentHistory: 'Недавно прослушанные',
  localPlaylists: 'Локальные плейлисты',
  downloadsTitle: 'Скачанные',
  downloadsEmpty: 'Пока нет скачанных треков',
  videoClip: 'Клип',
  artworkMode: 'Обложка',
  backgroundClipMode: 'На фоне',
  fullscreen: 'На весь экран',
  exitFullscreen: 'Выйти из полноэкранного',
  videoUnavailable: 'Видеоклип недоступен для этого трека',
  videoLoading: 'Загрузка клипа...',
  greetingHello: 'Привет, {name}..',
  greetingGuest: 'Привет! Приятного прослушивания..',
  farewellText: 'Пока, пока..',
  farewellSub: 'До скорой встречи в FlopyTubeM',
  resumeLocalTitle: 'Продолжить последний трек?',
  resumeDeviceTitle: 'Недавно на другом устройстве',
  resumeAction: 'Включить',
  resumeFromPos: 'С {pos}',
  stats: {
    title: 'Статистика прослушивания',
    subtitle: 'Ваша музыкальная активность',
    today: 'За сегодня',
    week: 'За неделю',
    month: 'За месяц',
    allTime: 'За всё время',
    totalPlays: 'Всего включений',
    favoriteTrack: 'Любимый трек',
    topTracks: 'Чаще всего слушали',
    topArtists: 'Любимые исполнители',
    accountHistory: 'История аккаунта YT Music',
    playsUnit: 'раз',
    empty: 'Включите пару треков, чтобы появилась статистика',
    sourceNote: 'Время считается локальным плеером; история подтягивается с аккаунта YouTube Music',
  },
  downloadTrack: 'Скачать на диск',
  downloadedTrack: 'Скачано',
  downloadingTrack: 'Скачивание...',
  deleteDownload: 'Удалить скачанный файл',
  lyricsOffsetLabel: 'Синхр.',
  lyricsSyncTitle: 'Сдвиг синхронизации текста (раньше / позже)',
  lyricsSyncEarlier: 'Текст спешит (−)',
  lyricsSyncLater: 'Текст отстаёт (+)',
  lyricsSyncReset: 'Сбросить сдвиг',
  refreshLyrics: 'Обновить текст песни',
  transcribeAi: 'Распознать текст ИИ',
  retranscribeAi: 'Перегенерировать ИИ',
  alignPlainAi: 'Синхронизировать текст по аудио (ИИ)',
  transcribingAi: 'Распознавание ИИ...',
  lyricsSourceTitle: 'Источник текста',
  lyricsSourceAuto: 'Авто (по приоритету)',
  lyricsSourceCached: 'В кеше',
  lyricsSourceSyncedTag: 'Синхр.',
  lyricsSourcesEnabled: 'Онлайн-источники текста',
  whisperAutoFallbackLabel: 'Авто-распознавание ИИ, если текст не найден',
  whisperUseVadLabel: 'Silero VAD (пропускать проигрыши, быстрее и чище)',
  whisperVocalSepLabel: 'Отделять вокал UVR-MDX-NET (точнее на музыке, ~64 МБ)',
  whisperSmartModelLabel: 'Авто-выбор модели по языку трека',
  whisperTitle: 'Распознавание текста и источники (AI)',
  whisperDesc: 'Локальные нейросети sherpa-onnx и whisper.cpp без отправки аудио в сеть',
  whisperModelLabel: 'Модель распознавания',
  whisperLangLabel: 'Язык распознавания',
  whisperDownload: 'Скачать',
  whisperDownloading: 'Загрузка...',
  whisperDelete: 'Удалить',
  whisperInstalled: 'Установлена',
  badgeRecommended: 'Рекомендуется',
  badgeBestQuality: 'Макс. качество',
  badgeHighAccuracy: 'Высокая точность',
  badgeLight: 'Лёгкая',
  badgeBestRu: 'Топ RU + EN',
  badgeBestJp: 'Топ JP / KO / EN',
  badgeBestMusic: 'Спец. для песен',
  miniPlayer: 'Мини-плеер поверх окон',
  miniOpenMain: 'Открыть основное окно',
  syncTitle: 'Синхронизация по локальной сети',
  syncDesc: 'Передача очереди, продолжение трека и синк настроек/EQ/плейлистов по Wi-Fi',
  syncThisDevice: 'Это устройство',
  syncNoPeers: 'Устройства FlopyTubeM в локальной сети пока не найдены',
  syncManualPlaceholder: 'IP:порт вручную (напр. 192.168.1.42:47822)',
  syncConnectBtn: 'Подключить',
  syncSendHandoff: 'Передать плеер',
  syncPullHandoff: 'Продолжить здесь',
  syncPushBundle: 'Отправить пресеты и плейлисты',
  syncPullBundle: 'Забрать пресеты и плейлисты',
  syncHandoffSent: 'Очередь и позиция переданы на устройство',
  syncHandoffPulled: 'Воспроизведение перехвачено',
  syncHandoffEmpty: 'На устройстве сейчас ничего не играет',
  syncBundleDone: 'Синхронизация завершена (пресетов: {presets}, треков добавлено: {tracks})',
  handoffTitle: 'Продолжить на другом устройстве',
  syncQrTitle: 'Быстрое подключение по QR или коду',
  syncQrDesc: 'Отсканируйте QR на телефоне или введите 6-значный код. При желании сразу передайте сессию аккаунта.',
  syncRefreshCode: 'Обновить код',
  syncCodePlaceholder: '6-значный код (напр. 482910)',
  syncCodeBtn: 'По коду',
  syncShareAccount: 'Передать аккаунт',
  syncAccountShared: 'Аккаунт отправлен на устройство {name}',
  syncPairedSuccess: 'Подключено к {name}',
  noClipHint: 'Для этого трека нет видеоклипа',
  albumLabel: 'Альбом',
  quickLiked: 'Любимая волна',
  quickHistory: 'Недавние',
  quickDownloads: 'Офлайн-треки',
  quickPlaylists: 'Плейлисты',
  ytmPlaylists: 'Плейлисты YouTube Music',
  tracksCount: 'треков',
  recentSearches: 'История поиска',
  clearHistory: 'Очистить историю',
  filters: {
    ALL: 'Всё',
    SONGS: 'Треки',
    VIDEOS: 'Клипы',
    ALBUMS: 'Альбомы',
    ARTISTS: 'Исполнители',
    PLAYLISTS: 'Плейлисты',
  },
  auth: {
    title: 'Аккаунт YouTube Music',
    guest: 'Гостевой режим',
    connected: 'Подключен',
    signInWeb: 'Войти через Google',
    waitingWeb: 'Завершите вход в открывшемся окне...',
    importExport: 'Токен синхронизации (FLOPYM1:) или Cookie',
    tokenPlaceholder: 'Вставьте FLOPYM1:... или SAPISID=... строку cookie',
    importBtn: 'Импортировать',
    exportBtn: 'Скопировать FLOPYM1 токен',
    copiedToken: 'Токен скопирован в буфер обмена',
    logout: 'Выйти из аккаунта',
  },
  closePrompt: {
    title: 'Закрыть FlopyTubeM?',
    body: 'Закрыть приложение полностью или свернуть его в системный трей, чтобы музыка продолжала играть в фоне?',
    rememberNote: 'Выбор запомнится для следующих закрытий. Изменить его можно в Настройках.',
    minimizeTray: 'Свернуть в трей',
    exitApp: 'Закрыть приложение',
  },
  cachePrompt: {
    title: 'Что можно кэшировать?',
    body: 'Выберите, какие данные FlopyTubeM может автоматически сохранять, чтобы не занимать лишнее место и трафик без вашего ведома.',
    audioLabel: 'Кэширование аудио при прослушивании',
    audioOff: 'Не кэшировать',
    audioLiked: 'Только любимые',
    audioAll: 'Все треки',
    lyricsLabel: 'Кэшировать тексты песен локально',
    clipsLabel: 'Предзагружать видеоклипы в фоне',
    limitLabel: 'Лимит дискового кэша аудио',
    note: 'Изменить эти параметры и очистить кэш можно в любой момент в Настройках.',
    save: 'Сохранить выбор',
    disableAll: 'Отключить всё',
  },
  settingsSections: {
    general: 'Язык и регион',
    appearance: 'Дизайн и окно',
    audio: 'Аудио и система',
    network: 'Сеть и прокси',
    storage: 'Кэш и данные',
  },
  prefs: {
    interfaceLang: 'Язык интерфейса',
    contentLang: 'Язык контента YT Music (hl)',
    contentCountry: 'Регион рекомендаций (gl)',
    themeMode: 'Тема оформления',
    themeSystem: 'Системная',
    themeLight: 'Светлая',
    themeDark: 'Тёмная',
    themeAmoled: 'AMOLED',
    paletteSource: 'Источник палитры MD3',
    paletteDynamic: 'Обложка трека',
    paletteDefault: 'Стандартная',
    paletteCustom: 'Свой цвет',
    customColor: 'Акцентный цвет',
    surfaceStyle: 'Стиль поверхностей',
    surfaceMd3: 'Material 3 Expressive',
    surfaceGlass: 'Liquid Glass',
    appIcon: 'Иконка приложения',
    iconAuto: 'По теме',
    iconAurora: 'Aurora',
    iconVinyl: 'Винил',
    iconExpressive: 'MD3',
    iconFrost: 'Зима',
    windowMica: 'Системный фон Windows 11 (Acrylic/Mica)',
    winterTheme: 'Зимнее оформление (снег и иней)',
    customCursor: 'Кастомный курсор с эффектами',
    customCursorDesc: 'Плавный курсор и лёгкие искры/волны при клике (оптимизировано GPU)',
    launchAnimation: 'Анимация запуска',
    closeBehavior: 'Действие при закрытии крестиком',
    closeAsk: 'Спрашивать',
    closeExit: 'Закрывать',
    closeTray: 'В трей',
    smtcIntegration: 'Интеграция с панелью Windows (SMTC)',
    audioQuality: 'Качество потока',
    qualityAuto: 'Авто',
    qualityHigh: 'Высокое',
    qualityMedium: 'Среднее',
    qualityLow: 'Эконом',
    normalization: 'Нормализация громкости',
    crossfadeDuration: 'Кроссфейд между треками',
    crossfadeOff: 'Выкл.',
    gaplessPlayback: 'Пропуск тишины (Gapless)',
    autoplayRadio: 'Автомикс (бесконечное радио)',
    outputDevice: 'Устройство вывода звука',
    defaultDevice: 'Системное по умолчанию',
    proxyMode: 'Режим прокси',
    proxySystem: 'Система',
    proxyDirect: 'Напрямую',
    proxyHttp: 'HTTP',
    proxySocks5: 'SOCKS5',
    proxyHost: 'Хост / IP',
    proxyPort: 'Порт',
    proxyUser: 'Логин (опц.)',
    proxyPass: 'Пароль (опц.)',
    testConnection: 'Проверить соединение',
    applyProxy: 'Применить сеть',
    cacheUsed: 'Занято кэшем на диске',
    cacheLimitMb: 'Лимит дискового кэша',
    cacheAudioMode: 'Кэшировать аудио на диск',
    cacheAudioOff: 'Выкл.',
    cacheAudioLiked: 'Только любимые',
    cacheAudioAll: 'Все треки',
    cacheLyrics: 'Кэшировать тексты песен',
    prefetchClips: 'Предзагружать видеоклипы в фоне',
    clearCache: 'Очистить весь кэш',
    clearLyricsCache: 'Очистить кэш текстов',
    openCacheFolder: 'Папка кэша',
    cacheOff: 'Выкл.',
    cacheCleared: 'Очищено',
    downloadFolder: 'Папка для скачивания треков',
    downloadFormat: 'Формат загрузки',
    formatMp3: 'MP3 (высокое качество + теги)',
    formatOriginal: 'Исходный (WebM / M4A)',
    downloadSubfolders: 'Сортировать в подпапки по исполнителю',
    downloadEmbedCover: 'Вшивать обложку и метаданные в файл',
    chooseFolder: 'Выбрать папку',
    openFolder: 'Открыть',
  },
  clearQueue: 'Очистить',
  moveUp: 'Выше',
  moveDown: 'Ниже',
  quickPicks: 'Быстрый выбор',
  shuffleLiked: 'Перемешать любимые',
  openStats: 'Моя статистика',
};

const en: Translations = {
  appName: 'FlopyTubeM',
  home: 'Home',
  explore: 'Explore',
  search: 'Search',
  library: 'Library',
  settings: 'Settings',
  account: 'Account',
  searchPlaceholder: 'Songs, albums, artists...',
  searchHint: 'Ctrl+K',
  retry: 'Retry',
  back: 'Back',
  loadMore: 'Load more',
  noTracksPlaying: 'Nothing playing',
  selectTrackHint: 'Pick a track from Home or Search',
  queue: 'Queue',
  queueSourceLabel: 'Source',
  startRadio: 'Start Radio Mix',
  sleepTimer: 'Sleep Timer',
  sleepOff: 'Off',
  sleepAfterTrack: 'End of track',
  sleepMinutesUnit: 'min',
  equalizer: 'Equalizer & Audio FX',
  eqEnabled: 'Enable equalizer',
  eqBassBoost: 'Bass Boost',
  eqReverb: 'Reverb / Room',
  eqSpatial: 'Spatial Width',
  eqSpeed: 'Playback speed',
  eqSavePreset: 'Save',
  eqPresetName: 'Preset name',
  lyrics: 'Lyrics',
  noLyrics: 'Lyrics unavailable for this track',
  instrumental: 'Instrumental track',
  syncedLyrics: 'Synced lyrics',
  plainLyrics: 'Plain lyrics',
  playAll: 'Play all',
  shuffle: 'Shuffle',
  repeat: 'Repeat',
  playNext: 'Play next',
  addToQueue: 'Add to queue',
  like: 'Like',
  unlike: 'Unlike',
  addToPlaylist: 'Add to playlist',
  removeFromPlaylist: 'Remove from playlist',
  deletePlaylist: 'Delete playlist',
  createPlaylist: 'New playlist',
  newPlaylistName: 'Playlist title',
  create: 'Create',
  cancel: 'Cancel',
  likedSongs: 'Liked Songs',
  recentHistory: 'Recently Played',
  localPlaylists: 'Local Playlists',
  downloadsTitle: 'Downloads',
  downloadsEmpty: 'No downloaded tracks yet',
  videoClip: 'Video',
  artworkMode: 'Artwork',
  backgroundClipMode: 'Backdrop',
  fullscreen: 'Fullscreen',
  exitFullscreen: 'Exit fullscreen',
  videoUnavailable: 'No video stream available for this track',
  videoLoading: 'Loading clip...',
  greetingHello: 'Hello, {name}..',
  greetingGuest: 'Hey there! Enjoy the music..',
  farewellText: 'Bye, bye..',
  farewellSub: 'See you soon in FlopyTubeM',
  resumeLocalTitle: 'Resume your last track?',
  resumeDeviceTitle: 'Recently on another device',
  resumeAction: 'Resume',
  resumeFromPos: 'From {pos}',
  stats: {
    title: 'Listening Stats',
    subtitle: 'Your playback activity',
    today: 'Today',
    week: 'This week',
    month: 'This month',
    allTime: 'All time',
    totalPlays: 'Total plays',
    favoriteTrack: 'Favorite track',
    topTracks: 'Most played tracks',
    topArtists: 'Top artists',
    accountHistory: 'YT Music account history',
    playsUnit: 'plays',
    empty: 'Play a few tracks to build your listening stats',
    sourceNote: 'Time is tracked by the player; recent history syncs from your YouTube Music account',
  },
  downloadTrack: 'Download track',
  downloadedTrack: 'Downloaded',
  downloadingTrack: 'Downloading...',
  deleteDownload: 'Delete downloaded file',
  lyricsOffsetLabel: 'Sync',
  lyricsSyncTitle: 'Lyrics timing offset (earlier / later)',
  lyricsSyncEarlier: 'Delay lyrics (−)',
  lyricsSyncLater: 'Advance lyrics (+)',
  lyricsSyncReset: 'Reset offset',
  refreshLyrics: 'Reload lyrics',
  transcribeAi: 'Transcribe with AI',
  retranscribeAi: 'Regenerate with AI',
  alignPlainAi: 'Sync lyrics to audio (AI)',
  transcribingAi: 'AI transcribing...',
  lyricsSourceTitle: 'Lyrics source',
  lyricsSourceAuto: 'Auto (priority order)',
  lyricsSourceCached: 'Cached',
  lyricsSourceSyncedTag: 'Synced',
  lyricsSourcesEnabled: 'Online lyrics sources',
  whisperAutoFallbackLabel: 'Auto-transcribe with AI when lyrics not found',
  whisperUseVadLabel: 'Silero VAD (skip instrumentals, faster & cleaner)',
  whisperVocalSepLabel: 'UVR vocal isolation (clearer on loud music, ~64 MB)',
  whisperSmartModelLabel: 'Auto-pick best installed model by track script',
  whisperTitle: 'AI Transcription & Sources',
  whisperDesc: 'Offline sherpa-onnx & whisper.cpp neural engines (zero audio uploaded)',
  whisperModelLabel: 'Recognition model',
  whisperLangLabel: 'Recognition language',
  whisperDownload: 'Download',
  whisperDownloading: 'Downloading...',
  whisperDelete: 'Delete',
  whisperInstalled: 'Installed',
  badgeRecommended: 'Recommended',
  badgeBestQuality: 'Best quality',
  badgeHighAccuracy: 'High accuracy',
  badgeLight: 'Light',
  badgeBestRu: 'Best RU + EN',
  badgeBestJp: 'Best JP / KO / EN',
  badgeBestMusic: 'Best for songs',
  miniPlayer: 'Mini Player (always on top)',
  miniOpenMain: 'Open main window',
  syncTitle: 'LAN Sync (PC ↔ Android)',
  syncDesc: 'Handoff queue & playback position or sync settings, EQ presets and playlists over Wi-Fi',
  syncThisDevice: 'This device',
  syncNoPeers: 'No FlopyTubeM devices found on your local network yet',
  syncManualPlaceholder: 'Manual IP:port (e.g. 192.168.1.42:47822)',
  syncConnectBtn: 'Connect',
  syncSendHandoff: 'Send playback',
  syncPullHandoff: 'Continue here',
  syncPushBundle: 'Push settings & playlists',
  syncPullBundle: 'Pull settings & playlists',
  syncHandoffSent: 'Playback queue and position sent',
  syncHandoffPulled: 'Playback resumed from peer',
  syncHandoffEmpty: 'Peer is not playing anything right now',
  syncBundleDone: 'Sync complete ({presets} presets, {tracks} tracks added)',
  handoffTitle: 'Continue on another device',
  syncQrTitle: 'Quick connect via QR or code',
  syncQrDesc: 'Scan this QR on your phone or enter the 6-digit code. Optionally pass your account session along.',
  syncRefreshCode: 'Refresh code',
  syncCodePlaceholder: '6-digit code (e.g. 482910)',
  syncCodeBtn: 'Pair code',
  syncShareAccount: 'Share account',
  syncAccountShared: 'Account shared with {name}',
  syncPairedSuccess: 'Connected to {name}',
  noClipHint: 'No music video available for this track',
  albumLabel: 'Album',
  quickLiked: 'Shuffle Liked',
  quickHistory: 'History',
  quickDownloads: 'Downloads',
  quickPlaylists: 'Playlists',
  ytmPlaylists: 'YouTube Music Playlists',
  tracksCount: 'tracks',
  recentSearches: 'Search History',
  clearHistory: 'Clear history',
  filters: {
    ALL: 'All',
    SONGS: 'Songs',
    VIDEOS: 'Videos',
    ALBUMS: 'Albums',
    ARTISTS: 'Artists',
    PLAYLISTS: 'Playlists',
  },
  auth: {
    title: 'YouTube Music Account',
    guest: 'Guest mode',
    connected: 'Connected',
    signInWeb: 'Sign in with Google',
    waitingWeb: 'Complete sign-in in the popup window...',
    importExport: 'Sync Token (FLOPYM1:) or Cookie header',
    tokenPlaceholder: 'Paste FLOPYM1:... or SAPISID=... cookie header',
    importBtn: 'Import session',
    exportBtn: 'Copy FLOPYM1 token',
    copiedToken: 'Transfer token copied to clipboard',
    logout: 'Sign out',
  },
  closePrompt: {
    title: 'Close FlopyTubeM?',
    body: 'Exit the application completely or minimize to the system tray so playback keeps running?',
    rememberNote: 'Your choice will be remembered for next time. You can change it anytime in Settings.',
    minimizeTray: 'Minimize to tray',
    exitApp: 'Exit app',
  },
  cachePrompt: {
    title: 'Choose What to Cache',
    body: 'Pick exactly what FlopyTubeM is allowed to cache automatically so it never stores unwanted audio or video data.',
    audioLabel: 'Cache played audio on disk',
    audioOff: 'Off',
    audioLiked: 'Liked only',
    audioAll: 'All played',
    lyricsLabel: 'Cache lyrics locally',
    clipsLabel: 'Prefetch video clips in background',
    limitLabel: 'Audio disk cache limit',
    note: 'You can change these rules or clear cached files anytime in Settings.',
    save: 'Save preferences',
    disableAll: 'Disable all',
  },
  settingsSections: {
    general: 'Language & Region',
    appearance: 'Design & Window',
    audio: 'Audio & System',
    network: 'Network & Proxy',
    storage: 'Cache & Storage',
  },
  prefs: {
    interfaceLang: 'Interface language',
    contentLang: 'YT Music content language (hl)',
    contentCountry: 'Recommendations country (gl)',
    themeMode: 'Theme mode',
    themeSystem: 'System',
    themeLight: 'Light',
    themeDark: 'Dark',
    themeAmoled: 'AMOLED',
    paletteSource: 'MD3 Palette source',
    paletteDynamic: 'Album artwork',
    paletteDefault: 'Default Violet',
    paletteCustom: 'Custom color',
    customColor: 'Accent seed color',
    surfaceStyle: 'Surface style',
    surfaceMd3: 'Material 3 Expressive',
    surfaceGlass: 'Liquid Glass',
    appIcon: 'App icon',
    iconAuto: 'Sync theme',
    iconAurora: 'Aurora',
    iconVinyl: 'Vinyl',
    iconExpressive: 'MD3',
    iconFrost: 'Frost',
    windowMica: 'Windows 11 backdrop (Acrylic/Mica)',
    winterTheme: 'Winter theme (snow & frost)',
    customCursor: 'Custom cursor & click trail',
    customCursorDesc: 'Smooth pointer with subtle GPU-friendly click ripples & micro-sparks',
    launchAnimation: 'Launch splash animation',
    closeBehavior: 'Close button behavior',
    closeAsk: 'Ask',
    closeExit: 'Exit app',
    closeTray: 'Tray',
    smtcIntegration: 'Windows Media Controls (SMTC)',
    audioQuality: 'Streaming quality',
    qualityAuto: 'Auto',
    qualityHigh: 'High',
    qualityMedium: 'Medium',
    qualityLow: 'Data saver',
    normalization: 'Loudness normalization',
    crossfadeDuration: 'Crossfade duration',
    crossfadeOff: 'Off',
    gaplessPlayback: 'Silence trim (Gapless)',
    autoplayRadio: 'Auto-Radio Mix (autoplay)',
    outputDevice: 'Audio output device',
    defaultDevice: 'System default',
    proxyMode: 'Proxy mode',
    proxySystem: 'System',
    proxyDirect: 'Direct',
    proxyHttp: 'HTTP',
    proxySocks5: 'SOCKS5',
    proxyHost: 'Host / IP',
    proxyPort: 'Port',
    proxyUser: 'Username (opt.)',
    proxyPass: 'Password (opt.)',
    testConnection: 'Test connection',
    applyProxy: 'Apply network',
    cacheUsed: 'Disk cache footprint',
    cacheLimitMb: 'Disk cache limit',
    cacheAudioMode: 'Cache audio on disk',
    cacheAudioOff: 'Off',
    cacheAudioLiked: 'Liked only',
    cacheAudioAll: 'All played',
    cacheLyrics: 'Cache lyrics locally',
    prefetchClips: 'Prefetch video clips in background',
    clearCache: 'Clear all cache',
    clearLyricsCache: 'Clear lyrics cache',
    openCacheFolder: 'Cache folder',
    cacheOff: 'Off',
    cacheCleared: 'Cleared',
    downloadFolder: 'Track downloads folder',
    downloadFormat: 'Download format',
    formatMp3: 'MP3 (high quality + tags)',
    formatOriginal: 'Original (WebM / M4A)',
    downloadSubfolders: 'Organize into artist subfolders',
    downloadEmbedCover: 'Embed cover art & ID3 metadata',
    chooseFolder: 'Choose folder',
    openFolder: 'Open',
  },
  clearQueue: 'Clear',
  moveUp: 'Move up',
  moveDown: 'Move down',
  quickPicks: 'Quick Picks',
  shuffleLiked: 'Shuffle Liked',
  openStats: 'My Stats',
};

export function getTranslations(lang: AppLanguage): Translations {
  return lang === 'EN' ? en : ru;
}
