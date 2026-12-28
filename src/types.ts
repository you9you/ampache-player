
export interface Music {
    // Ampache id
    id: string;

    // 音乐URL
    src: string;

    // 标题
    title: string;

    // 作者
    artist: string;

    // 封面(可选)
    cover?: string;

    // TODO: 更多信息
    // "time": 273,
    // "bitrate": 1536000,// bitrate/1000
    // "mime": "audio\/wav",
}

export enum AmpacheAuthType {
    UserWithPassword = 'User / Password',
    UserWithApiKey = 'User / ApiKey',
}

export interface Setting {
    language: string;
    ampacheURL: string;
    ampacheAuthType: AmpacheAuthType;
    ampacheUsername: string;
    ampachePassword: string;
    ampacheApiKey: string;

    randomizer: boolean;
}
