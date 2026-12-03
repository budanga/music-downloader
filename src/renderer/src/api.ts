/**
 * `window.api`: the renderer's only door to the Rust backend (src-tauri/src/commands),
 * through Tauri commands and events. Components call window.api, never invoke() directly.
 */
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { LibraryFilters, LibrarySort, AppSettings, SearchResult } from '../../shared/types'
import type { DownloadRequest, DownloadProgress } from '../../shared/download.types'

/** A backend command; results are typed by the components that use them */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const call = <T = any>(command: string, args?: Record<string, unknown>) => invoke<T>(command, args)

/** Subscribes to a backend event and returns a synchronous unsubscribe */
function on<T>(event: string, cb: (payload: T) => void): () => void {
  let unlisten: (() => void) | null = null
  let cancelled = false
  listen<T>(event, (e) => cb(e.payload)).then((fn) => {
    if (cancelled) fn()
    else unlisten = fn
  })
  return () => {
    cancelled = true
    unlisten?.()
  }
}

const api = {
  library: {
    getSongs: (filters?: LibraryFilters, sort?: LibrarySort) =>
      call('library_get_songs', { filters, sort }),
    getArtists: () => call('library_get_artists'),
    getAlbums: () => call('library_get_albums'),
    search: (query: string) => call('library_search', { query }),
    getSong: (id: string) => call('library_get_song', { id }),
    updateSong: (id: string, updates: object) => call('library_update_song', { id, updates }),
    deleteSong: (id: string, deleteFile?: boolean) =>
      call('library_delete_song', { id, deleteFile }),
    toggleFavorite: (id: string) => call('library_toggle_favorite', { id }),
    incrementPlayCount: (id: string) => call('library_increment_play_count', { id }),
    getRecentlyPlayed: (limit?: number) => call('library_get_recently_played', { limit }),
    getMostPlayed: (limit?: number) => call('library_get_most_played', { limit }),
    /** Removes artists and albums left without songs */
    cleanup: () => call('library_cleanup')
  },

  playlists: {
    list: () => call('playlist_list'),
    get: (id: string) => call('playlist_get', { id }),
    create: (name: string, description?: string, thumbnail?: string) =>
      call('playlist_create', { name, description, thumbnail }),
    update: (id: string, updates: object) => call('playlist_update', { id, updates }),
    delete: (id: string) => call('playlist_delete', { id }),
    getSongs: (playlistId: string) => call('playlist_get_songs', { playlistId }),
    addSong: (playlistId: string, songId: string) =>
      call('playlist_add_song', { playlistId, songId }),
    removeSong: (playlistId: string, songId: string) =>
      call('playlist_remove_song', { playlistId, songId }),
    reorder: (playlistId: string, songId: string, newIndex: number) =>
      call('playlist_reorder', { playlistId, songId, newIndex })
  },

  downloads: {
    start: (request: DownloadRequest) => call('download_start', { request }),
    pause: (id?: string) => call('download_pause', { id }),
    resume: (id?: string) => call('download_resume', { id }),
    cancel: (id: string) => call('download_cancel', { id }),
    retry: (id: string) => call('download_retry', { id }),
    getQueue: () => call('download_get_queue'),
    clearCompleted: () => call('download_clear_completed'),
    /** Searches YouTube or YouTube Music (per settings) for something to download */
    search: (query: string) =>
      call<{ success: true; results: SearchResult[] } | { success: false; error: string }>(
        'download_search',
        { query }
      )
  },

  settings: {
    getAll: () => call<AppSettings>('settings_get_all'),
    get: (key: keyof AppSettings) => call('settings_get', { key }),
    set: (key: keyof AppSettings, value: unknown) => call('settings_set', { key, value })
  },

  system: {
    openFile: (filePath: string) => call('system_open_file', { filePath }),
    showInFolder: (filePath: string) => call('system_show_in_folder', { filePath }),
    chooseDirectory: () => call('system_choose_directory'),
    checkYtdlp: () => call('system_check_ytdlp'),
    updateYtdlp: () => call('system_update_ytdlp'),
    getDefaultDownloadPath: () => call('system_get_default_download_path'),
    minimizeWindow: () => call('system_minimize_window'),
    maximizeWindow: () => call('system_maximize_window'),
    closeWindow: () => call('system_close_window')
  },

  /** Events pushed by the backend */
  on: {
    downloadProgress: (cb: (progress: DownloadProgress) => void) => on('download:progress', cb),
    downloadCompleted: (cb: (data: { downloadId: string; song: object }) => void) =>
      on('download:completed', cb),
    downloadFailed: (cb: (data: { downloadId: string; error: string }) => void) =>
      on('download:failed', cb),
    librarySongAdded: (cb: (song: object) => void) => on('library:song-added', cb),
    librarySongUpdated: (cb: (song: object) => void) => on('library:song-updated', cb),
    libraryPlaylistAdded: (cb: (playlist: object) => void) => on('library:playlist-added', cb)
  }
}

export type AppAPI = typeof api

declare global {
  interface Window {
    api: AppAPI
  }
}

window.api = api
