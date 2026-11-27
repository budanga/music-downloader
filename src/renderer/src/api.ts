/**
 * `window.api` for the Tauri shell: the same object the Electron preload exposes
 * (src/preload/index.ts), backed by Tauri commands and events instead of ipcRenderer.
 * Typed as ElectronAPI so both stay in sync and no component has to change.
 */
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { ElectronAPI } from '../../preload/index'
import type { LibraryFilters, LibrarySort, AppSettings } from '../../shared/types'
import type { DownloadRequest, DownloadProgress } from '../../shared/download.types'

/** True when running inside Tauri rather than Electron */
export const isTauri = '__TAURI_INTERNALS__' in window

/** Subscribes to a backend event and returns a synchronous unsubscribe, like the preload */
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

const api: ElectronAPI = {
  library: {
    getSongs: (filters?: LibraryFilters, sort?: LibrarySort) =>
      invoke('library_get_songs', { filters, sort }),
    getArtists: () => invoke('library_get_artists'),
    getAlbums: () => invoke('library_get_albums'),
    search: (query: string) => invoke('library_search', { query }),
    getSong: (id: string) => invoke('library_get_song', { id }),
    updateSong: (id: string, updates: object) => invoke('library_update_song', { id, updates }),
    deleteSong: (id: string, deleteFile?: boolean) =>
      invoke('library_delete_song', { id, deleteFile }),
    toggleFavorite: (id: string) => invoke('library_toggle_favorite', { id }),
    incrementPlayCount: (id: string) => invoke('library_increment_play_count', { id }),
    getRecentlyPlayed: (limit?: number) => invoke('library_get_recently_played', { limit }),
    getMostPlayed: (limit?: number) => invoke('library_get_most_played', { limit }),
    cleanup: () => invoke('library_cleanup')
  },

  playlists: {
    list: () => invoke('playlist_list'),
    get: (id: string) => invoke('playlist_get', { id }),
    create: (name: string, description?: string, thumbnail?: string) =>
      invoke('playlist_create', { name, description, thumbnail }),
    update: (id: string, updates: object) => invoke('playlist_update', { id, updates }),
    delete: (id: string) => invoke('playlist_delete', { id }),
    getSongs: (playlistId: string) => invoke('playlist_get_songs', { playlistId }),
    addSong: (playlistId: string, songId: string) =>
      invoke('playlist_add_song', { playlistId, songId }),
    removeSong: (playlistId: string, songId: string) =>
      invoke('playlist_remove_song', { playlistId, songId }),
    reorder: (playlistId: string, songId: string, newIndex: number) =>
      invoke('playlist_reorder', { playlistId, songId, newIndex })
  },

  downloads: {
    start: (request: DownloadRequest) => invoke('download_start', { request }),
    pause: (id?: string) => invoke('download_pause', { id }),
    resume: (id?: string) => invoke('download_resume', { id }),
    cancel: (id: string) => invoke('download_cancel', { id }),
    retry: (id: string) => invoke('download_retry', { id }),
    getQueue: () => invoke('download_get_queue'),
    clearCompleted: () => invoke('download_clear_completed'),
    search: (query: string) => invoke('download_search', { query })
  },

  settings: {
    getAll: () => invoke<AppSettings>('settings_get_all'),
    get: (key: keyof AppSettings) => invoke('settings_get', { key }),
    set: (key: keyof AppSettings, value: unknown) => invoke('settings_set', { key, value })
  },

  system: {
    openFile: (filePath: string) => invoke('system_open_file', { filePath }),
    showInFolder: (filePath: string) => invoke('system_show_in_folder', { filePath }),
    chooseDirectory: () => invoke('system_choose_directory'),
    chooseFile: () => invoke('system_choose_file'),
    checkYtdlp: () => invoke('system_check_ytdlp'),
    updateYtdlp: () => invoke('system_update_ytdlp'),
    getDefaultDownloadPath: () => invoke('system_get_default_download_path'),
    minimizeWindow: () => invoke('system_minimize_window'),
    maximizeWindow: () => invoke('system_maximize_window'),
    closeWindow: () => invoke('system_close_window')
  },

  on: {
    downloadProgress: (cb: (progress: DownloadProgress) => void) => on('download:progress', cb),
    downloadCompleted: (cb: (data: { downloadId: string; song: object }) => void) =>
      on('download:completed', cb),
    downloadFailed: (cb: (data: { downloadId: string; error: string }) => void) =>
      on('download:failed', cb),
    librarySongAdded: (cb: (song: object) => void) => on('library:song-added', cb),
    librarySongDeleted: (cb: (id: string) => void) => on('library:song-deleted', cb),
    librarySongUpdated: (cb: (song: object) => void) => on('library:song-updated', cb),
    libraryPlaylistAdded: (cb: (playlist: object) => void) => on('library:playlist-added', cb),
    libraryPlaylistDeleted: (cb: (id: string) => void) => on('library:playlist-deleted', cb)
  }
}

if (isTauri) window.api = api
