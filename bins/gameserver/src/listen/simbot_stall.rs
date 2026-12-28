//! Server-side purchase of a live simbot listing.
use crate::simbot::stall::{self, BotStall, StallBridge, StallListing, VirtualStallManager};
use jx_simbot::OptionFilter;

/// Called after taking the dialog. Recheck live stock, distance, price and funds before committing.
pub fn purchase(
    world: &crate::listen::World,
    buyer: &str,
    id: u32,
    uid: u32,
    quoted_price: i32,
) -> String {
    let mut hosts = world.simbot.lock().expect("simbot");
    let Some(host) = hosts
        .as_mut()
        .filter(|h| h.config.enabled && h.config.stalls.enabled)
    else {
        return "fail no_stall\n".into();
    };
    let Some(bot) = stall::vendor(host, id) else {
        return "fail no_stall\n".into();
    };
    let key = crate::simbot::birth::account_of(bot);
    let mut accounts = world.accounts.lock().expect("accounts");
    let Some(seller) = accounts.get(&key).and_then(|a| a.role.as_ref()) else {
        return "fail no_stall\n".into();
    };
    let Some(me) = accounts.get(buyer).and_then(|a| a.role.as_ref()) else {
        return "fail enter first\n".into();
    };
    if !stall::nearby(me, seller) {
        return "fail too_far\n".into();
    }
    let Some(item) = seller.stats.bag.iter().find(|i| i.uid == uid).cloned() else {
        return "fail item_not_found\n".into();
    };
    let Some(price) = stall::price_for(&item, &host.config.stalls) else {
        return "fail invalid_item\n".into();
    };
    if price != quoted_price {
        return "fail price_changed\n".into();
    }
    let filter = OptionFilter::new(host.config.economy.blocked_options.clone());
    let data = crate::listen::item_to_data(&item);
    if filter.is_item_blocked(&data) {
        return "fail blocked_option\n".into();
    }
    let Some(cash) = crate::trade::checked_add_cash(me.stats.cash, -price) else {
        return "fail no_money\n".into();
    };
    let Some(seller_cash) = crate::trade::checked_add_cash(seller.stats.cash, price) else {
        return "fail cash_overflow\n".into();
    };
    // Check capacity on a copy because stacking can partially modify the bag.
    let mut next = me.stats.clone();
    if next.add_to_bag(item).is_err() {
        return "fail bag_full\n".into();
    }
    next.cash = cash;
    let mut manager = VirtualStallManager::default();
    manager.stalls.insert(
        key.clone(),
        BotStall {
            bot_name: key.clone(),
            world: seller.world,
            x: seller.x,
            y: seller.y,
            greeting: String::new(),
            listings: vec![StallListing { item: data, price }],
        },
    );
    if let Err(reason) = manager.buy_item(
        &key,
        buyer,
        uid,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
        &filter,
        &host.store,
    ) {
        return format!("fail {reason}\n");
    }
    let seller = accounts.get_mut(&key).unwrap().role.as_mut().unwrap();
    seller.stats.remove_from_bag(uid);
    seller.stats.cash = seller_cash;
    seller.inv_dirty = true;
    seller.stat_dirty = true;
    let me = accounts.get_mut(buyer).unwrap().role.as_mut().unwrap();
    me.stats = next;
    me.inv_dirty = true;
    me.stat_dirty = true;
    let reply = format!(
        "{}{}ok simbot_stall_buy\n",
        me.stats.inv_lines(),
        me.stats.stat_line(&world.player_tables)
    );
    host.dirty = true;
    drop(accounts);
    drop(hosts);
    crate::listen::save_account_snapshot(world, buyer);
    reply
}
