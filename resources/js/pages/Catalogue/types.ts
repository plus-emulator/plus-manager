export type Page = {
    id: number;
    caption: string;
    icon: number;
    header: string | null;
    teaser: string | null;
    secondary: string | null;
    required_permission: string | null;
    can_delete: boolean;
    layout: string;
    position: number;
    visible: boolean;
    enabled: boolean;
    parent_id: number | null;
    offer_count: number;
};

export type Product = {
    kind: string;
    furniture_id: number | null;
    badge_code: string | null;
    item_name: string | null;
    public_name: string | null;
    amount: number;
    extra_param: string;
};

export type Offer = {
    id: number;
    name: string;
    position: number;
    credits: number;
    points: number;
    points_type: number;
    enabled: boolean;
    placements: number;
    products: Product[];
};
