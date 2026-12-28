export interface ResponseError {
    error: {
        errorAction: string;
        errorCode: string;
        errorMessage: string;
        errorType: string;
    };
}

export interface ResponsePing {
    session_expire: string;
    server: string;
    version: string;
    compatible: string;
    auth: string;
    api: string;
    update: string;
    add: string;
    clean: string;
    songs: number;
    albums: number;
    artists: number;
    genres: number;
    playlists: number;
    users: number;
    catalogs: number;
    videos: number;
    podcasts: number;
    podcast_episodes: number;
    shares: number;
    licenses: number;
    live_streams: number;
    labels: number;
}

export interface ResponsePingError {
    server: string;
    version: string;
    compatible: string;
}

export interface ResponseHandshake {
    auth: string;
    api: string;
    session_expire: string;
    update: string;
    add: string;
    clean: string;
    songs: number;
    albums: number;
    artists: number;
    genres: number;
    playlists: number;
    users: number;
    catalogs: number;
    videos: number;
    podcasts: number;
    podcast_episodes: number;
    shares: number;
    licenses: number;
    live_streams: number;
    labels: number;
}

export interface ResponseGoodbye {
    success:string;
}

export interface ResponseSong {
    id: string;
    title: string;
    name: string;
    artist: {
        id: string;
        name: string;
        prefix?: string;
        basename: string;
    };
    album: {
        id: string;
        name: string;
        prefix?: string;
        basename: string;
    };
    genre: {
        id: string;
        name: string;
    }[];
    albumartist: {
        id: string;
        name: string;
        prefix?: string;
        basename: string;
    };
    filename: string;
    track: number;
    playlisttrack: number;
    time: number;
    year: number;
    bitrate: number;
    rate: number;
    mode: string;
    mime: string;

    // 地址
    url: string;
    size: number;
    mbid: string;
    album_mbid: string;
    artist_mbid: string;
    albumartist_mbid: string;

    // 封面
    art: string;
    flag: number;
    preciserating: number;
    rating: number;
    averagerating: number;
    playcount: number;
    catalog: number;
    composer: string;
    channels?: string;
    comment: string;
    publisher: string;
    language: string;
    replaygain_album_gain: number;
    replaygain_album_peak: number;
    replaygain_track_gain: number;
    replaygain_track_peak: number;
}