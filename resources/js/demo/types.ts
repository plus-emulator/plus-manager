export type DemoRequest = {
    path: string;
    method: string;
    query: URLSearchParams;
    data: Record<string, unknown>;
};

export type DemoPage = {
    component: string;
    props: Record<string, unknown>;
    url?: string;
    status?: string;
    errors?: Record<string, string>;
};
