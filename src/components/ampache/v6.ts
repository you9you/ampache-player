import CryptoJS from 'crypto-js';
import { fetch } from '@tauri-apps/plugin-http';
import type * as types from './v6_types';

// https://ampache.org/api/api-json-methods
export default class {
    private URL = '';
    private auth = '';

    readonly info = {
        songs: 0,
    }

    constructor(URL = '') {
        this.URL = URL;
    }

    setURL(URL: string) {
        this.URL = URL;
    }

    async ping(version?: string): Promise<types.ResponsePing | types.ResponsePingError> {
        return await this.request('ping', {
            auth: this.auth,
            version,
        }) as types.ResponsePing | types.ResponsePingError;
    }

    async handshake_password(username: string, password: string, version?: string): Promise<types.ResponseHandshake> {
        //action=handshake&auth=PASSPHRASE&timestamp=TIME&version=6.0.0&user=USER
        /*
        $time = time();
        $key = hash('sha256', 'mypassword');
        $passphrase = hash('sha256', $time . $key);
        */
        let time = parseInt((new Date().getTime() / 1000).toString()).toString();
        let key = CryptoJS.SHA256(password).toString();
        let passphrase = CryptoJS.SHA256(time + key).toString();

        let response = await this.request('handshake', {
            auth: passphrase,
            timestamp: time,
            user: username,
            version,
        }) as types.ResponseHandshake | types.ResponseError;

        // throw
        if ((response as types.ResponseError).error !== undefined) {
            throw new Error((response as types.ResponseError).error.errorMessage);
        }

        this.setInfo(response as types.ResponseHandshake);
        return response as types.ResponseHandshake;
    }

    async handshake_apikey(username: string, apikey: string, version?: string): Promise<types.ResponseHandshake> {
        //action=handshake&auth=PASSPHRASE&version=6.0.0
        /*
        $user = 'username';
        $key = hash('sha256', 'myapikey');
        $passphrase = hash('sha256', $user . $key);
        */
        let key = CryptoJS.SHA256(apikey).toString();
        let passphrase = CryptoJS.SHA256(username + key).toString();
        let response = await this.request('handshake', {
            auth: passphrase,
            version,
        }) as types.ResponseHandshake | types.ResponseError;

        // throw
        if ((response as types.ResponseError).error !== undefined) {
            throw new Error((response as types.ResponseError).error.errorMessage);
        }

        this.setInfo(response as types.ResponseHandshake);
        return response as types.ResponseHandshake;
    }

    async goodbye(): Promise<types.ResponseGoodbye> {
        let response = await this.request('handshake', {
            auth: this.auth,
        }) as types.ResponseGoodbye | types.ResponseError;

        // throw
        if ((response as types.ResponseError).error !== undefined) {
            throw new Error((response as types.ResponseError).error.errorMessage);
        }

        return response as types.ResponseGoodbye;
    }

    /**
     * Returns songs based on the specified filter
     * 
     * @param filter Filter results to match this string
     * @param exact 0, 1 (if true filter is exact = rather than fuzzy LIKE)
     * @param add ISO 8601 Date Format (2020-09-16) Find objects with an 'add' date newer than the specified date
     * @param update ISO 8601 Date Format (2020-09-16) Find objects with an 'update' time newer than the specified date
     * @param offset Return results starting from this index position
     * @param limit Maximum number of results
     * @param cond Apply additional filters to the browse using ; separated comma string pairs (e.g. 'filter1,value1;filter2,value2')
     * @param sort Sort name or comma-separated key pair. (e.g. 'name,order') Default order 'ASC' (e.g. 'name,ASC' == 'name')
     * @returns 
     */
    async songs(filter?: string, exact?: boolean, add?: any, update?: any,
        offset?: number, limit?: number, cond?: string, sort?: string): Promise<{ song: types.ResponseSong[] }> {

        let response = await this.request('songs', {
            auth: this.auth,
            filter,
            exact,
            add,
            update,
            offset,
            limit,
            cond,
            sort,
        }) as { song: types.ResponseSong[] } | types.ResponseError;

        // throw
        if ((response as types.ResponseError).error !== undefined) {
            throw new Error((response as types.ResponseError).error.errorMessage);
        }

        return response as { song: types.ResponseSong[] };
    }

    private async setInfo(response: types.ResponseHandshake) {
        this.auth = response.auth;
        this.info.songs = response.songs;
        //TODO
    }

    private async request(action: string, query: Record<string, any>): Promise<any> {
        // Tauri 2: URL 放行范围在 src-tauri/capabilities/default.json 的 http scope 里配置
        const params = new URLSearchParams();
        params.set('action', action);
        for (const [key, value] of Object.entries(query)) {
            if (value !== undefined && value !== null) {
                params.set(key, String(value));
            }
        }

        let response = await fetch(`${this.URL}/server/json.server.php?${params.toString()}`);

        if (!response.ok) {
            throw new Error(`HTTP Status: ${response.status}`);
        }

        return response.json();
    }
}